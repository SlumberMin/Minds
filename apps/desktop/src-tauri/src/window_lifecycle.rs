//! The tray and the title bar share the normal Tauri exit path.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use minds_terminal::TerminalRegistry;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};

use crate::{glass_overlay, logging, session::SessionManager, trace_observer};

pub fn handle(app: &AppHandle, event: RunEvent) {
    match event {
        // Do not intercept CloseRequested. Only after main really closes
        // should its optional, usually hidden overlay stop keeping us alive.
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Destroyed,
            ..
        } if label == "main" && app.get_webview_window(glass_overlay::LABEL).is_some() => {
            app.exit(0);
        }
        RunEvent::Exit => shutdown(&app.state(), &app.state()),
        _ => {}
    }
}

fn shutdown(sessions: &SessionManager, terminals: &Mutex<TerminalRegistry>) {
    for id in sessions.open_sessions() {
        let _ = sessions.close(&id);
    }
    if let Ok(mut registry) = terminals.lock() {
        registry.close_all();
    }

    // close() queues a graceful stop. Allow the pumps to deliver their final
    // batches before flushing, without waiting forever for an unresponsive one.
    let deadline = Instant::now() + Duration::from_secs(1);
    while !sessions.open_sessions().is_empty() {
        if Instant::now() >= deadline {
            logging::warn("window", "exit: timed out waiting for session workers");
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Err(error) = trace_observer::flush_pending() {
        logging::warn("trace", &error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime_synthetic::{Clock, EventScript, SyntheticAdapter};
    use std::sync::Arc;

    #[test]
    fn exit_drains_all_sessions_and_is_safe_to_repeat() {
        let sessions = SessionManager::new();
        let terminals = Mutex::new(TerminalRegistry::new());
        for id in ["first", "second"] {
            sessions
                .open(
                    id.to_string(),
                    Arc::new(|| {
                        let script: EventScript = serde_json::from_str(include_str!(
                            "../../../../packages/runtime-contract/fixtures/demo-conversation.json"
                        ))
                        .unwrap();
                        Ok(Box::new(SyntheticAdapter::new(script, Clock::Instant)))
                    }),
                    Arc::new(|_| {}),
                    Default::default(),
                )
                .unwrap();
        }
        assert_eq!(sessions.open_sessions().len(), 2);
        shutdown(&sessions, &terminals);
        assert!(sessions.open_sessions().is_empty());
        shutdown(&sessions, &terminals);
    }
}
