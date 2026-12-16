use super::*;

/// Tell the host which session it is actually attached to.
///
/// The domain contract has a `bound` event precisely so the UI can leave its
/// "connecting" state. It carries the runtime's own id, which only `get_state`
/// knows, but waiting for that round trip before announcing anything would put
/// a needless ~150 ms in front of the first paint. So the bind goes out at
/// once with the id the host asked for, and the real one — plus any title —
/// follows when `get_state` answers. A failure still leaves the view usable,
/// because the first event already moved it out of "connecting".
/// Publish the session's model, read from the runtime's own state.
///
/// `model_changed` is an empty notification, so the value has to come from
/// `get_state`. Called at bind time and after a change.
pub(super) fn announce_model(client: &omp_rpc::Client, events: &Sender<RuntimeEvent>) {
    if let Ok(event) = read_model(client) {
        let _ = events.send(event);
    }
}

pub(super) fn read_model(client: &omp_rpc::Client) -> Result<RuntimeEvent, RuntimeError> {
    let state = client
        .call(&omp_rpc::GetStateCommand {})
        .map_err(|error| RuntimeError::Adapter(error.to_string()))?;
    model_event(state)
}

pub(super) fn model_event(state: omp_rpc::SessionState) -> Result<RuntimeEvent, RuntimeError> {
    let model = state
        .model
        .ok_or_else(|| RuntimeError::Adapter("引擎未返回当前模型".into()))?;
    Ok(RuntimeEvent::ModelChanged {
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
    })
}

/// Map the runtime's effective selector onto the domain's. `Inherit` means the
/// session has no selector of its own, which reads as `Auto` to the user.
pub(super) fn effective_thinking_level(level: omp_rpc::ThinkingLevel) -> ThinkingLevel {
    use omp_rpc::ThinkingLevel as Wire;
    match level {
        Wire::Inherit => ThinkingLevel::Auto,
        Wire::Off => ThinkingLevel::Off,
        Wire::Minimal => ThinkingLevel::Minimal,
        Wire::Low => ThinkingLevel::Low,
        Wire::Medium => ThinkingLevel::Medium,
        Wire::High => ThinkingLevel::High,
        Wire::Xhigh => ThinkingLevel::Xhigh,
        Wire::Persistent => ThinkingLevel::Persistent,
        Wire::Max => ThinkingLevel::Max,
    }
}

/// Map a selector the user picked onto the domain's. Unknown values are not
/// possible on the wire, so the mapping is total.
pub(super) fn thinking_level(level: omp_rpc::ConfiguredThinkingLevel) -> ThinkingLevel {
    use omp_rpc::ConfiguredThinkingLevel as Wire;
    match level {
        Wire::Auto | Wire::Inherit => ThinkingLevel::Auto,
        Wire::Off => ThinkingLevel::Off,
        Wire::Minimal => ThinkingLevel::Minimal,
        Wire::Low => ThinkingLevel::Low,
        Wire::Medium => ThinkingLevel::Medium,
        Wire::High => ThinkingLevel::High,
        Wire::Xhigh => ThinkingLevel::Xhigh,
        Wire::Persistent => ThinkingLevel::Persistent,
        Wire::Max => ThinkingLevel::Max,
    }
}

/// Map the domain's selector back onto the wire's.
pub(super) fn wire_thinking_level(level: ThinkingLevel) -> omp_rpc::ConfiguredThinkingLevel {
    use omp_rpc::ConfiguredThinkingLevel as Wire;
    match level {
        ThinkingLevel::Auto => Wire::Auto,
        ThinkingLevel::Off => Wire::Off,
        ThinkingLevel::Minimal => Wire::Minimal,
        ThinkingLevel::Low => Wire::Low,
        ThinkingLevel::Medium => Wire::Medium,
        ThinkingLevel::High => Wire::High,
        ThinkingLevel::Xhigh => Wire::Xhigh,
        ThinkingLevel::Persistent => Wire::Persistent,
        ThinkingLevel::Max => Wire::Max,
    }
}

pub(super) fn announce_bound(
    client: &omp_rpc::Client,
    events: &Sender<RuntimeEvent>,
    requested: &str,
    session_cell: &host_bridge::SessionCell,
    cwd: Option<String>,
) {
    let _ = events.send(RuntimeEvent::Bound {
        session: minds_runtime::domain::SessionRef {
            session_id: requested.to_string(),
            cwd: cwd.clone(),
            title: None,
        },
    });
    let Ok(state) = client.call(&omp_rpc::GetStateCommand {}) else {
        return;
    };
    // A host-owned session keeps its host id. An unbound probe can pick up
    // the runtime id until a successful takeover assigns the new owner.
    if requested.is_empty()
        && !state.session_id.is_empty()
        && let Ok(mut cell) = session_cell.write()
    {
        *cell = state.session_id.clone();
    }
    if state.session_id.is_empty() || state.session_id == requested && state.session_name.is_none()
    {
        return;
    }
    let _ = events.send(RuntimeEvent::Bound {
        session: minds_runtime::domain::SessionRef {
            session_id: state.session_id,
            cwd,
            title: state.session_name,
        },
    });
}

/// A startup failure as a user-facing notice: cause, then what to do.
pub(super) fn startup_notice(problem: startup::StartupProblem) -> RuntimeEvent {
    RuntimeEvent::Notice {
        notice: minds_runtime::domain::Notice {
            level: minds_runtime::domain::NoticeLevel::Error,
            message: problem.notice(),
            code: Some("omp.startup".into()),
        },
    }
}

/// The worker loop. Split out so tests can drive it with a fake client.
///
/// `child` and `stderr` are kept so a stream that ends without a `shutdown` can
/// be given a real cause: OMP validates its arguments before opening the RPC
/// channel and then exits 0, so a bad `--session-id` looks exactly like a crash
/// unless its stderr is read.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_session(
    client: omp_rpc::Client,
    frames: Receiver<omp_rpc::Event>,
    session_cell: host_bridge::SessionCell,
    commands: Receiver<HostCommand>,
    queries: Receiver<QueryJob>,
    events: Sender<RuntimeEvent>,
    shutdown: Receiver<StopReason>,
    process: RuntimeProcess,
    mut stderr: Option<std::process::ChildStderr>,
    replay_history: bool,
) {
    let mut translator = translate::Translator::new();
    let mut open = true;

    // Replay the transcript unless the host already painted it from the session
    // file — in that case replaying would render every message twice. A failure
    // is reported but not fatal: a fresh session legitimately has no history, and
    // a read error must not stop the user from talking.
    if replay_history {
        match history::read_history(&client) {
            Ok(history) if !history.is_empty() => {
                for event in history {
                    if events.send(event).is_err() {
                        let _ = client.close();
                        process.stop();
                        return;
                    }
                }
            }
            Ok(_) => {}
            Err(message) => {
                let _ = events.send(RuntimeEvent::Notice {
                    notice: minds_runtime::domain::Notice {
                        level: minds_runtime::domain::NoticeLevel::Warning,
                        message: format!("无法读取会话历史：{message}"),
                        code: Some("omp.history".into()),
                    },
                });
            }
        }
    }

    // Ask for delta message updates. Without this OMP re-sends every
    // accumulated snapshot it carries on each `message_update`, so a long
    // session's traffic grows with the message, not the update. Delta
    // projection only trims `message_update` frames — start/end keep their
    // payloads, and the adapter reads just the `delta` increments the
    // projection passes through — so rendered output is identical. A failure
    // is non-fatal: OMP defaults to full snapshots.
    let _ = client.call(&SetEventFilterDelta {
        events: None,
        message_updates: Some(omp_rpc::MessageUpdates::Delta),
    });

    while open {
        // Commands from the host.
        while let Ok(command) = commands.try_recv() {
            if let Err(error) = submit_command(&client, &command) {
                let _ = events.send(RuntimeEvent::Notice {
                    notice: minds_runtime::domain::Notice {
                        level: minds_runtime::domain::NoticeLevel::Error,
                        message: error,
                        code: Some("omp.command".into()),
                    },
                });
            }
        }

        // Queries from the host. Each is a blocking round trip, but they are
        // rare and short; answering one delays the next frame poll by that
        // round trip only.
        while let Ok((query, reply)) = queries.try_recv() {
            let result = answer_query(&client, &query, &events);
            if let (RuntimeQuery::AttachSession(id), Ok(RuntimeQueryResult::Stats(_))) =
                (&query, &result)
            {
                *session_cell.write().expect("session identity") = id.clone();
                announce_bound(&client, &events, id, &session_cell, None);
                announce_model(&client, &events);
            }
            let _ = reply.send(result);
        }

        if let Ok(reason) = shutdown.try_recv() {
            let _ = events.send(RuntimeEvent::Stopped { reason });
            break;
        }

        // Frames from the runtime.
        match frames.try_recv() {
            Ok(event) => {
                let translated = handle_frame(&client, &mut translator, event);
                for domain_event in translated {
                    if events.send(domain_event).is_err() {
                        open = false;
                        break;
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // The stream ended without a shutdown, so the process is gone
                // or is going. Read its stderr now: that is where OMP reports
                // argument and startup problems.
                let problem = factory_failure(&process, stderr.take());
                if let Some(problem) = problem {
                    let _ = events.send(startup_notice(problem));
                }
                let _ = events.send(RuntimeEvent::Stopped {
                    reason: StopReason::Crashed,
                });
                open = false;
            }
        }
    }
    let _ = client.close();
    process.stop();
}

/// Classify why the runtime stopped after its event stream ended.
///
/// A clean `shutdown` never reaches this. Anything else is treated as a
/// failure, and the child's stderr is the only place a real reason can come
/// from: validation errors exit 0, so the exit code alone says nothing.
fn factory_failure(
    process: &RuntimeProcess,
    stderr: Option<std::process::ChildStderr>,
) -> Option<startup::StartupProblem> {
    process.stop();
    let text = stderr
        .map(|mut handle| {
            use std::io::Read;
            let mut buffer = String::new();
            let _ = handle.read_to_string(&mut buffer);
            buffer
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return None;
    }
    Some(startup::classify_startup_failure(&text, ""))
}
