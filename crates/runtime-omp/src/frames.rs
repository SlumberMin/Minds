use super::transport::{effective_thinking_level, thinking_level};
use super::*;

/// Translate one wire event into zero or more domain events.
///
/// Visible to tests so the wire→domain mapping can be exercised against
/// recorded frames without a runtime.
pub fn handle_frame(
    client: &omp_rpc::Client,
    translator: &mut translate::Translator,
    event: omp_rpc::Event,
) -> Vec<RuntimeEvent> {
    translate_frame(Some(client), translator, event)
}

/// Replay the production decoder without I/O by supplying no client.
pub fn translate_frame(
    client: Option<&omp_rpc::Client>,
    translator: &mut translate::Translator,
    event: omp_rpc::Event,
) -> Vec<RuntimeEvent> {
    use omp_rpc::{Event, RpcNotification};

    match event {
        Event::Notification(notification) => match notification {
            RpcNotification::RpcAgentEvent(agent_event) => {
                translate_agent_event(client, translator, agent_event)
            }
            RpcNotification::PromptResult(result) => {
                let status = translate::map_prompt_status(result.status);
                let mut events = translator.prompt_error_events(&result).events;
                events.extend(translator.turn_yielded(status).events);
                events
            }
            RpcNotification::SessionSettled(_) => translator.session_settled().events,
            RpcNotification::ExtensionUiRequest(request) => {
                // Every UI request must be answered or the runtime's tool call
                // blocks forever. An outcome that needs a cancellation reports
                // the id back so the caller can send it (risk R7).
                let outcome = ui::translate_ui_request(request, &translator.pending_calls());
                let (events, cancel) = ui::apply(translator, outcome);
                if let (Some(client), Some(request_id)) = (client, cancel) {
                    let _ = client.send(&omp_rpc::RpcInbound::ExtensionUiResponse(
                        omp_rpc::ExtensionUiResponse::CancelUiResponse(omp_rpc::CancelUiResponse {
                            id: request_id,
                            cancelled: omp_rpc::LitTrue,
                            timed_out: None,
                        }),
                    ));
                }
                events
            }
            RpcNotification::Ready(_) => Vec::new(),
            RpcNotification::SubagentLifecycle(lifecycle) => {
                let payload = lifecycle.payload;
                let phase = match payload.status {
                    omp_rpc::SubagentLifecycleStatus::Started => {
                        minds_runtime::domain::SubagentPhase::Started
                    }
                    _ => minds_runtime::domain::SubagentPhase::Finished,
                };
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: payload.id,
                        phase,
                        title: payload.description.or(Some(payload.agent)),
                        status: Some(payload.status.as_str().to_owned()),
                    },
                }]
            }
            RpcNotification::SubagentProgress(progress) => {
                let payload = progress.payload;
                let id = payload
                    .parent_tool_call_id
                    .clone()
                    .unwrap_or_else(|| format!("{}-{}", payload.agent, payload.index));
                let title = payload
                    .assignment
                    .clone()
                    .unwrap_or_else(|| payload.task.chars().take(120).collect());
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: id,
                        phase: minds_runtime::domain::SubagentPhase::Updated,
                        title: Some(title),
                        status: None,
                    },
                }]
            }
            RpcNotification::SubagentEvent(inner) => {
                // The subagent's own session frame: activity ping only; its
                // inner events belong to that session's transcript.
                vec![RuntimeEvent::Subagent {
                    event: minds_runtime::domain::SubagentEvent {
                        subagent_id: inner.payload.id,
                        phase: minds_runtime::domain::SubagentPhase::Updated,
                        title: None,
                        status: None,
                    },
                }]
            }
            // A catalog of slash commands, pushed at startup. Nothing renders it
            // yet (that is the composer's command menu, Phase 3); it is a known
            // frame, not protocol drift, so it produces no event rather than an
            // "unrecognised" warning on every launch.
            RpcNotification::AvailableCommandsUpdate(update) => {
                // 122 commands arrive here at startup. Dropping the frame kept
                // every one of them invisible; the event is what a command menu
                // is built from.
                let commands = update
                    .commands
                    .iter()
                    .map(|command| minds_runtime::domain::SlashCommand {
                        name: command.name.clone(),
                        description: command.description.clone(),
                        argument_hint: command.input.as_ref().and_then(|input| input.hint.clone()),
                        aliases: command.aliases.clone().unwrap_or_default(),
                        source: format!("{:?}", command.source).to_lowercase(),
                    })
                    .collect();
                vec![RuntimeEvent::CommandsAvailable { commands }]
            }
            RpcNotification::ExtensionError(error) => {
                translator
                    .notice(
                        minds_runtime::domain::NoticeLevel::Warning,
                        &error.error,
                        Some("omp.extension".into()),
                    )
                    .events
            }
            other => {
                let wire_type = notification_name(&other);
                translator
                    .unknown(wire_type, serde_json::json!({ "note": "unmodelled frame" }))
                    .events
            }
        },
        Event::UnmatchedResponse(response) => {
            translator
                .notice(
                    minds_runtime::domain::NoticeLevel::Warning,
                    &format!("收到没有对应请求的响应：{}", response.command),
                    Some("omp.unmatched-response".into()),
                )
                .events
        }
        Event::Undecodable { raw, error } => translator
            .notice(
                minds_runtime::domain::NoticeLevel::Warning,
                &format!("无法解析的帧：{error}"),
                Some("omp.undecodable".into()),
            )
            .events
            .into_iter()
            .map(|event| match event {
                RuntimeEvent::Notice { .. } => RuntimeEvent::Unknown {
                    wire_type: "undecodable".into(),
                    payload: raw.clone(),
                },
                other => other,
            })
            .collect(),
    }
}

fn notification_name(notification: &omp_rpc::RpcNotification) -> &'static str {
    use omp_rpc::RpcNotification;
    match notification {
        RpcNotification::SubagentLifecycle(_) => "subagent_lifecycle",
        RpcNotification::SubagentProgress(_) => "subagent_progress",
        RpcNotification::SubagentEvent(_) => "subagent_event",
        RpcNotification::AvailableCommandsUpdate(_) => "available_commands_update",
        RpcNotification::ConfigUpdate(_) => "config_update",
        RpcNotification::SessionInfoUpdate(_) => "session_info_update",
        RpcNotification::RpcFrameError(_) => "rpc_frame_error",
        RpcNotification::Unknown(value) => {
            let _ = value;
            "unknown"
        }
        _ => "other",
    }
}

/// Record every `toolCall` block an assistant message announces, so a later
/// approval select can be associated with the call it belongs to.
fn announce_message_tool_calls(
    translator: &mut translate::Translator,
    message: &omp_rpc::AgentMessage,
) {
    let omp_rpc::AgentMessage::Assistant(assistant) = message else {
        return;
    };
    let Some(content) = &assistant.content else {
        return;
    };
    for block in content {
        let omp_rpc::AssistantContent::ToolCall(call) = block else {
            continue;
        };
        let (Some(id), Some(name)) = (call.id.clone(), call.name.clone()) else {
            continue;
        };
        translator.announce_tool_call(
            id,
            name,
            call.arguments.clone().map(serde_json::Value::Object),
        );
    }
}

fn translate_agent_event(
    client: Option<&omp_rpc::Client>,
    translator: &mut translate::Translator,
    event: omp_rpc::RpcAgentEvent,
) -> Vec<RuntimeEvent> {
    use omp_rpc::RpcAgentEvent;

    match event {
        RpcAgentEvent::AgentStart(_) => vec![RuntimeEvent::TurnStarted {
            turn_id: translator.begin_turn(),
        }],
        // `ModelChangedEvent` is an empty notification: it says the model
        // changed without saying to what. The value comes from `get_state`,
        // which is the only place the runtime reports it.
        // Fetch the new model and emit it so the UI updates.
        RpcAgentEvent::ModelChanged(_) => {
            let Some(client) = client else {
                return Vec::new();
            };
            let Ok(state) = client.call(&omp_rpc::GetStateCommand {}) else {
                return Vec::new();
            };
            let Some(model) = state.model else {
                return Vec::new();
            };
            vec![RuntimeEvent::ModelChanged {
                provider: model.provider,
                model_id: model.id,
                model_name: model.name,
                thinking_level: state
                    .configured_thinking_level
                    .map(thinking_level)
                    .or(state.thinking_level.map(effective_thinking_level)),
                thinking_levels: state
                    .thinking_levels
                    .unwrap_or_default()
                    .into_iter()
                    .map(thinking_level)
                    .collect(),
            }]
        }
        RpcAgentEvent::MessageUpdate(update) => {
            let message_id = update.message_id.unwrap_or_else(|| "streaming".into());
            use omp_rpc::AssistantMessageEvent;
            match update.assistant_message_event {
                AssistantMessageEvent::TextDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            delta.delta.as_deref(),
                            None,
                        )
                        .events
                }
                AssistantMessageEvent::ThinkingDelta(delta) => {
                    translator
                        .message_delta(
                            &message_id,
                            minds_runtime::domain::MessageRole::Assistant,
                            None,
                            delta.delta.as_deref(),
                        )
                        .events
                }
                // The done frame carries the final message: replace the
                // streamed text with it so any drift from deltas (inline
                // edits, rewrites) is corrected, not accumulated forever.
                AssistantMessageEvent::Done(done) => {
                    let text = done.message.as_ref().and_then(|message| {
                        message.content.as_ref().map(|blocks| {
                            let mut text = String::new();
                            for block in blocks {
                                if let omp_rpc::AssistantContent::Text(part) = block
                                    && let Some(chunk) = &part.text
                                {
                                    text.push_str(chunk);
                                }
                            }
                            text
                        })
                    });
                    match text {
                        Some(text) if !text.is_empty() => {
                            translator
                                .message_complete(
                                    &message_id,
                                    minds_runtime::domain::MessageRole::Assistant,
                                    &text,
                                )
                                .events
                        }
                        _ => Vec::new(),
                    }
                }
                AssistantMessageEvent::Error(error) => {
                    let detail = error
                        .error
                        .as_ref()
                        .and_then(|message| message.error_message.clone())
                        .unwrap_or_else(|| "模型服务返回错误".into());
                    translator.note_error_notice(&detail);
                    translator
                        .notice(
                            minds_runtime::domain::NoticeLevel::Error,
                            &detail,
                            Some("omp.assistant-error".into()),
                        )
                        .events
                }
                _ => Vec::new(),
            }
        }
        RpcAgentEvent::MessageStart(start) => {
            // A real assistant message announces its tool calls up front, and
            // that announcement — not the execution start — is what the approval
            // arrives against. Without recording it here, every real approval
            // would be classified `Partial`.
            announce_message_tool_calls(translator, &start.message);
            Vec::new()
        }
        RpcAgentEvent::ToolExecutionStart(start) => {
            translator
                .tool_started(&start.tool_call_id, &start.tool_name, start.args)
                .events
        }
        RpcAgentEvent::ToolExecutionUpdate(update) => {
            // Only textual partial results are appended; anything else would
            // need a UI decision this adapter has no business making.
            let chunk = update
                .partial_result
                .as_ref()
                .and_then(|value| value.as_str())
                .map(str::to_owned)
                .unwrap_or_default();
            if chunk.is_empty() {
                return Vec::new();
            }
            translator
                .tool_updated(&update.tool_call_id, &update.tool_name, &chunk)
                .events
        }
        RpcAgentEvent::ToolExecutionEnd(end) => {
            translator
                .tool_finished(
                    &end.tool_call_id,
                    &end.tool_name,
                    end.result.as_ref(),
                    end.is_error.unwrap_or(false),
                )
                .events
        }
        RpcAgentEvent::TurnEnd(end) => {
            // Usage rides on the turn's final message.
            if let omp_rpc::AgentMessage::Assistant(assistant) = &end.message {
                translator.record_usage(translate::usage_report(assistant.usage.as_ref()));
            }
            Vec::new()
        }
        RpcAgentEvent::AgentEnd(_) => Vec::new(),
        RpcAgentEvent::Notice(notice) => {
            translator
                .notice(
                    translate::map_notify_type(notice.level),
                    &notice.message,
                    Some("omp.notice".into()),
                )
                .events
        }
        other => {
            // Intentionally dropped: OMP sends many lifecycle frames
            // (AgentEnd, TurnStart, AutoCompaction*,
            // CacheWarming*, …) the adapter has nothing UI-visible to do with.
            // A Warning notice here would spam the transcript with the same
            // five discriminants every session — which is exactly what the user
            // saw at 22:17. A new event type that *should* drive the UI gets a
            // new `match` arm; silence is the safe default, not a bug.
            let _ = other;
            Vec::new()
        }
    }
}
