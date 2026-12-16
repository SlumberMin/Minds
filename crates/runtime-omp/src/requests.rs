use super::*;

/// Send a host command to the runtime.
///
/// UI answers are *host frames*, not commands: they are queued with
/// `Client::send` and never awaited, because the protocol correlates them by
/// request id rather than by a command id.
pub(super) fn submit_command(
    client: &omp_rpc::Client,
    command: &HostCommand,
) -> Result<(), String> {
    use minds_runtime::domain::UiAnswer;

    match command {
        HostCommand::Prompt { text, images } => {
            // The wire takes `{ type: "image", data: <base64>, mimeType }`, with
            // no provider metadata at all — an earlier note here claimed
            // otherwise and made this look unimplementable.
            let wire_images = translate_images(images)?;
            // `call`, not `prompt_and_wait`: the latter blocks until the whole
            // turn finishes, which would stall the event loop that has to
            // deliver the turn's frames — including approval requests.
            client
                .call(&omp_rpc::PromptCommand {
                    message: text.clone(),
                    images: wire_images,
                    streaming_behavior: None,
                })
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
        HostCommand::Steer { text } => client
            .call(&omp_rpc::SteerCommand {
                message: text.clone(),
                images: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Abort => client
            .call(&omp_rpc::AbortCommand {})
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::NavigateTree {
            entry_id,
            summarize,
        } => client
            .call(&omp_rpc::NavigateTreeCommand {
                entry_id: entry_id.clone(),
                summarize: Some(*summarize),
                custom_instructions: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Fork { entry_id } => client
            .call(&omp_rpc::ForkCommand {
                entry_id: entry_id.clone(),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Login { provider_id } => client
            .call(&omp_rpc::LoginCommand {
                provider_id: provider_id.clone(),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::Rename { name } => client
            .call(&omp_rpc::SetSessionNameCommand { name: name.clone() })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SwitchSession { session_id } => client
            .call(&omp_rpc::SwitchSessionCommand {
                session_path: None,
                session_id: Some(session_id.clone()),
                provider: None,
                model_id: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SwitchModel { provider, model_id } => client
            .call(&omp_rpc::SetModelCommand {
                provider: provider.clone(),
                model_id: model_id.clone(),
                thinking_level: None,
                role: None,
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::SetThinkingLevel { level } => client
            .call(&omp_rpc::SetThinkingLevelCommand {
                level: wire_thinking_level(*level),
            })
            .map(|_| ())
            .map_err(|error| error.to_string()),
        HostCommand::AnswerUi { answer } => {
            let response = match answer {
                // The wire answer for a `select` is the option's exact label.
                UiAnswer::Choice { request_id, value } | UiAnswer::Text { request_id, value } => {
                    omp_rpc::ExtensionUiResponse::ValueUiResponse(omp_rpc::ValueUiResponse {
                        id: request_id.clone(),
                        value: value.clone(),
                    })
                }
                // An `open_url` request is acknowledged once the user says they
                // are done; the runtime treats the value as "proceed".
                UiAnswer::OpenUrl { request_id } => {
                    omp_rpc::ExtensionUiResponse::ValueUiResponse(omp_rpc::ValueUiResponse {
                        id: request_id.clone(),
                        value: "ok".to_string(),
                    })
                }
                UiAnswer::Confirm { request_id, value } => {
                    omp_rpc::ExtensionUiResponse::ConfirmUiResponse(omp_rpc::ConfirmUiResponse {
                        id: request_id.clone(),
                        confirmed: *value,
                    })
                }
                UiAnswer::Ask {
                    request_id,
                    answers,
                } => omp_rpc::ExtensionUiResponse::AnswersUiResponse(omp_rpc::AnswersUiResponse {
                    id: request_id.clone(),
                    answers: answers
                        .iter()
                        .map(|answer| omp_rpc::AskAnswer {
                            id: answer.id.clone(),
                            selected_options: answer.selected_options.clone(),
                            custom_input: answer.custom_input.clone(),
                        })
                        .collect(),
                }),
                UiAnswer::Form { request_id, data } => {
                    omp_rpc::ExtensionUiResponse::DataUiResponse(omp_rpc::DataUiResponse {
                        id: request_id.clone(),
                        data: data.clone(),
                    })
                }
                UiAnswer::Cancel { request_id } => {
                    omp_rpc::ExtensionUiResponse::CancelUiResponse(omp_rpc::CancelUiResponse {
                        id: request_id.clone(),
                        cancelled: omp_rpc::LitTrue,
                        timed_out: None,
                    })
                }
            };
            client
                .send(&omp_rpc::RpcInbound::ExtensionUiResponse(response))
                .map_err(|error| error.to_string())
        }
    }
}

/// Answer one host query with a blocking round trip to the runtime.
pub(super) fn answer_query(
    client: &omp_rpc::Client,
    query: &RuntimeQuery,
    events: &Sender<RuntimeEvent>,
) -> Result<RuntimeQueryResult, RuntimeError> {
    match query {
        RuntimeQuery::AttachSession(id) => {
            submit_command(
                client,
                &HostCommand::SwitchSession {
                    session_id: id.clone(),
                },
            )
            .map_err(RuntimeError::Rejected)?;
            let stats = client
                .call(&omp_rpc::GetSessionStatsCommand {})
                .map_err(|error| RuntimeError::Adapter(error.to_string()))?;
            if &stats.session_id != id {
                return Err(RuntimeError::Rejected(
                    "引擎未确认目标会话，已取消连接。".into(),
                ));
            }
            Ok(RuntimeQueryResult::Stats(stats_from_wire(&stats)))
        }
        RuntimeQuery::SetThinkingLevel(level) => {
            submit_command(client, &HostCommand::SetThinkingLevel { level: *level })
                .map_err(RuntimeError::Rejected)?;
            let state = client
                .call(&omp_rpc::GetStateCommand {})
                .map_err(|error| RuntimeError::Adapter(error.to_string()))?;
            confirm_thinking(state, events)
        }
        RuntimeQuery::SessionStats => client
            .call(&omp_rpc::GetSessionStatsCommand {})
            .map(|stats| RuntimeQueryResult::Stats(stats_from_wire(&stats)))
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
        RuntimeQuery::SessionLease { session_ids } => client
            .call(&omp_rpc::GetSessionLeaseCommand {
                session_ids: session_ids.clone(),
            })
            .map(|lease| RuntimeQueryResult::Lease {
                held: lease.held,
                unknown: lease.unknown,
            })
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
        RuntimeQuery::LoginProviders => client
            .call(&omp_rpc::GetLoginProvidersCommand {})
            .map(|providers| RuntimeQueryResult::LoginProviders(providers_from_wire(&providers)))
            .map_err(|error| RuntimeError::Unsupported(error.to_string())),
    }
}

fn confirm_thinking(
    state: omp_rpc::SessionState,
    events: &Sender<RuntimeEvent>,
) -> Result<RuntimeQueryResult, RuntimeError> {
    // Effective effort alone cannot confirm a selector (auto can resolve to high).
    let configured = state
        .configured_thinking_level
        .ok_or_else(|| RuntimeError::Adapter("引擎未确认思考深度".into()))?;
    events
        .send(transport::model_event(state)?)
        .map_err(|_| RuntimeError::Adapter("会话已断开".into()))?;
    Ok(RuntimeQueryResult::ThinkingLevel(
        transport::thinking_level(configured),
    ))
}

/// Project the wire's session stats onto the domain shape.
///
/// A pure function so tests can pin the field mapping without a runtime: the
/// stats come from a different command than the turn events, so a renamed wire
/// field would otherwise surface only as zeros in the UI.
pub(super) fn stats_from_wire(wire: &omp_rpc::SessionStats) -> SessionStats {
    SessionStats {
        session_id: wire.session_id.clone(),
        user_messages: wire.user_messages,
        assistant_messages: wire.assistant_messages,
        tool_calls: wire.tool_calls,
        tool_results: wire.tool_results,
        total_messages: wire.total_messages,
        input_tokens: wire.tokens.input,
        output_tokens: wire.tokens.output,
        cache_read_tokens: wire.tokens.cache_read,
        cache_write_tokens: wire.tokens.cache_write,
        total_tokens: wire.tokens.total,
        reasoning_tokens: wire.tokens.reasoning,
        premium_requests: wire.premium_requests,
        cost: wire.cost,
        context: wire.context_usage.as_ref().map(|usage| ContextUsage {
            tokens: usage.tokens,
            context_window: usage.context_window,
            percent: usage.percent,
        }),
    }
}

/// Project the wire's login providers onto the domain shape.
pub(super) fn providers_from_wire(wire: &[omp_rpc::LoginProvider]) -> Vec<LoginProvider> {
    wire.iter()
        .map(|provider| LoginProvider {
            id: provider.id.clone(),
            name: provider.name.clone(),
            available: provider.available,
            authenticated: provider.authenticated,
        })
        .collect()
}

/// Login providers the runtime knows about, with auth state.
///
/// Asked of the live client rather than read from config: whether a provider is
/// authenticated is runtime state, and `models.yml` only says it exists.
pub fn login_providers(client: &omp_rpc::Client) -> Result<Vec<omp_rpc::LoginProvider>, String> {
    client
        .call(&omp_rpc::GetLoginProvidersCommand {})
        .map_err(|error| error.to_string())
}

/// Convert host image references into the wire's `ImageContent`.
///
/// A `data:` URL carries its own base64 and mime type, so it passes through. A
/// path or a bare `http(s)` URL is sent as `url` — the runtime fetches the latter
/// and rejects the former, which is the runtime's call to make rather than a
/// refusal here that would hide which case it was.
pub(super) fn translate_images(
    images: &[minds_runtime::domain::ImageRef],
) -> Result<Option<Vec<omp_rpc::ImageContent>>, String> {
    if images.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(images.len());
    for image in images {
        let source = image.source.trim();
        if let Some(rest) = source.strip_prefix("data:") {
            // `data:<mime>;base64,<payload>`
            let (header, payload) = rest
                .split_once(',')
                .ok_or_else(|| "图片的 data URL 缺少逗号".to_string())?;
            let mime = header.strip_suffix(";base64").unwrap_or(header);
            out.push(omp_rpc::ImageContent {
                r#type: Some(omp_rpc::LitImage),
                data: Some(payload.to_string()),
                mime_type: image
                    .mime_type
                    .clone()
                    .or_else(|| (!mime.is_empty()).then(|| mime.to_string())),
                detail: None,
                url: None,
                provider_file: None,
                extra: Default::default(),
            });
            continue;
        }
        if source.starts_with("http://") || source.starts_with("https://") {
            out.push(omp_rpc::ImageContent {
                r#type: Some(omp_rpc::LitImage),
                data: None,
                mime_type: image.mime_type.clone(),
                detail: None,
                url: Some(source.to_string()),
                provider_file: None,
                extra: Default::default(),
            });
            continue;
        }
        // A local path would need reading and base64-encoding here, which the
        // host does not do today; saying so beats sending an unusable payload.
        return Err(format!("暂不支持本地图片路径：{source}"));
    }
    Ok(Some(out))
}

#[cfg(test)]
mod thinking_tests {
    use super::*;

    fn state() -> omp_rpc::SessionState {
        serde_json::from_value(serde_json::json!({
            "sessionId": "test",
            "configuredThinkingLevel": "auto",
            "thinkingLevel": "high",
            "thinkingLevels": ["auto", "high"],
            "model": {
                "id": "m", "name": "M", "provider": "fixture", "api": "test",
                "baseUrl": "", "reasoning": true, "input": ["text"],
                "contextWindow": null, "maxTokens": null,
                "cost": {"input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0}
            }
        }))
        .expect("valid session state")
    }

    #[test]
    fn configured_auto_is_returned_and_published_even_when_resolved_to_high() {
        let (events, received) = channel();
        assert_eq!(
            confirm_thinking(state(), &events).expect("confirmed"),
            RuntimeQueryResult::ThinkingLevel(ThinkingLevel::Auto)
        );
        assert!(matches!(
            received.try_recv(),
            Ok(RuntimeEvent::ModelChanged {
                thinking_level: Some(ThinkingLevel::Auto),
                thinking_levels,
                ..
            }) if thinking_levels == [ThinkingLevel::Auto, ThinkingLevel::High]
        ));
    }

    #[test]
    fn effective_effort_alone_or_missing_model_cannot_confirm_a_change() {
        let (events, received) = channel();
        let mut missing_selector = state();
        missing_selector.configured_thinking_level = None;
        assert!(confirm_thinking(missing_selector, &events).is_err());
        let mut missing_model = state();
        missing_model.model = None;
        assert!(confirm_thinking(missing_model, &events).is_err());
        assert!(received.try_recv().is_err());
    }
}
