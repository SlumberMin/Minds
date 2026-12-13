use super::*;

/// Owns the adapter for one session: drains events into the pump, flushes on the
/// pump's cadence, applies commands, and restarts a crashed runtime under the
/// supervisor's policy.
///
/// A session only ends when the user stops it or the supervisor gives up. An
/// accidental runtime exit is restarted with backoff, and the UI sees a notice
/// either way, so a restart is never silent.
pub(super) fn pump_loop(
    mut events: std::sync::mpsc::Receiver<RuntimeEvent>,
    adapter: &mut Box<dyn RuntimeAdapter>,
    controls: std::sync::mpsc::Receiver<Control>,
    sink: BatchSink,
    config: PumpConfig,
    factory: AdapterFactory,
) {
    let mut pump = EventPump::with_config(config);
    // Watches for loops a model can get trapped in. It never aborts; a notice
    // with an abort button is offered instead (implementation notes §9).
    let mut stuck = StuckDetector::default();
    let mut supervisor = Supervisor::default();
    let mut generation = match supervisor.start() {
        SupervisorAction::Spawn { generation } => generation,
        _ => 1,
    };
    let _ = supervisor.process_ready(1, generation);
    let started_at = std::time::Instant::now();

    'session: loop {
        while let Ok(control) = controls.try_recv() {
            match control {
                Control::Command(command) => {
                    // A prompt may have only a local echo. Independent user questions
                    // must not count as consecutive autonomous assistant turns.
                    let user_input = matches!(
                        &command,
                        HostCommand::Prompt { .. } | HostCommand::Steer { .. }
                    );
                    if adapter.submit(command).is_err() {
                        pump.push(RuntimeEvent::Notice {
                            notice: minds_runtime::domain::Notice {
                                level: minds_runtime::domain::NoticeLevel::Error,
                                message: "操作未送达 AI 引擎，请确认连接后重试。".into(),
                                code: Some("runtime.command-rejected".into()),
                            },
                        });
                    } else if user_input {
                        stuck = StuckDetector::default();
                    }
                }
                Control::Ack(seq) => pump.ack(seq),
                Control::Inject(event) => pump.push(*event),
                Control::Query(job) => {
                    let _ = job.1.send(adapter.query(job.0));
                }
                Control::Stop(mode) => {
                    let _ = adapter.shutdown(mode);
                    break 'session;
                }
            }
        }

        let mut crashed = false;
        loop {
            match events.try_recv() {
                Ok(event) => {
                    if let Some(pattern) = stuck.observe(&event) {
                        pump.push(RuntimeEvent::Notice {
                            notice: minds_runtime::domain::Notice {
                                level: minds_runtime::domain::NoticeLevel::Warning,
                                message: pattern.message(),
                                code: Some(pattern.code().to_string()),
                            },
                        });
                    }
                    pump.push(event);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    crashed = true;
                    break;
                }
            }
        }

        if let Some(batch) = pump.flush(std::time::Instant::now()) {
            sink(batch);
        }

        if crashed {
            // Deliver whatever the dead incarnation left behind before deciding.
            while let Ok(event) = events.try_recv() {
                pump.push(event);
            }
            if let Some(batch) = pump.flush(std::time::Instant::now()) {
                sink(batch);
            }

            let action = supervisor.process_exited(1, started_at.elapsed());
            match action {
                SupervisorAction::RestartAfter {
                    delay,
                    generation: next,
                } => {
                    crate::logging::warn(
                        "supervisor",
                        &format!("runtime exited; restarting in {delay:?} as generation {next}"),
                    );
                    sink(restart_notice(delay));
                    std::thread::sleep(delay);
                    match factory() {
                        Ok(mut fresh) => match fresh.take_events() {
                            Some(receiver) => {
                                events = receiver;
                                *adapter = fresh;
                                generation = next;
                                let _ = supervisor.process_ready(1, generation);
                                // A new process starts a new turn counter; the
                                // UI keeps its transcript because message ids
                                // come from the runtime and are unique per
                                // process.
                                continue 'session;
                            }
                            None => {
                                crate::logging::error(
                                    "supervisor",
                                    "restart produced no event stream",
                                );
                                sink(failure_notice("新进程没有事件流"));
                                break 'session;
                            }
                        },
                        Err(message) => {
                            crate::logging::error(
                                "supervisor",
                                &format!("restart failed: {message}"),
                            );
                            sink(failure_notice(&message.to_string()));
                            break 'session;
                        }
                    }
                }
                SupervisorAction::GiveUp => {
                    crate::logging::error("supervisor", "giving up after repeated start failures");
                    sink(failure_notice(
                        "Runtime 连续多次启动失败，已停止自动重启。请手动重试。",
                    ));
                    break 'session;
                }
                _ => break 'session,
            }
        }

        std::thread::sleep(Duration::from_millis(2));
    }

    // Final drain: deliver anything still queued after the runtime stopped.
    while let Ok(event) = events.try_recv() {
        pump.push(event);
    }
    if let Some(batch) = pump.flush(std::time::Instant::now()) {
        sink(batch);
    }
    let _ = adapter.shutdown(ShutdownMode::Force);
}

fn restart_notice(delay: Duration) -> EventBatch {
    EventBatch {
        seq: 0,
        events: vec![RuntimeEvent::Notice {
            notice: minds_runtime::domain::Notice {
                level: minds_runtime::domain::NoticeLevel::Warning,
                message: format!("Runtime 已退出，{} 毫秒后自动重启。", delay.as_millis()),
                code: Some("runtime.restart".into()),
            },
        }],
    }
}

fn failure_notice(message: &str) -> EventBatch {
    EventBatch {
        seq: 0,
        events: vec![
            RuntimeEvent::Notice {
                notice: minds_runtime::domain::Notice {
                    level: minds_runtime::domain::NoticeLevel::Error,
                    message: message.to_string(),
                    code: Some("runtime.restart-failed".into()),
                },
            },
            RuntimeEvent::Stopped {
                reason: minds_runtime::domain::StopReason::Crashed,
            },
        ],
    }
}
