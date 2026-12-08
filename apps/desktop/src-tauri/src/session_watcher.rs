//! Watching the session directory, so the list is current without a refresh.
//!
//! The session index is a scan of files the runtime owns, not a directory
//! Minds owns, so nothing in the app writes there. The user (or another
//! harness, or the runtime itself) does — and until now the only way to see
//! that was a manual refresh.
//!
//! The watcher is deliberately quiet: it reports "something changed" and
//! nothing else. What changed, and whether it matters, is the index's job when
//! it re-scans. Every failure path here ends the same way — no watcher, the
//! list still works, the user just refreshes by hand.

use std::path::PathBuf;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};

/// The event name the renderer listens for.
pub const SESSIONS_CHANGED: &str = "sessions-changed";

/// A running watcher. Dropping it stops the thread and the OS subscription.
pub struct SessionWatcher {
    stop: Sender<()>,
    // The watcher itself must stay alive; dropping it unsubscribes.
    _watcher: Box<RecommendedWatcher>,
}

impl SessionWatcher {
    /// Start watching the sessions root, if there is one.
    ///
    /// `on_change` is called from the watcher thread with the app handle
    /// already cloned in, so it can emit to the renderer.
    pub fn start<F>(root: Option<PathBuf>, on_change: F) -> Option<Self>
    where
        F: Fn() + Send + 'static,
    {
        let root = root?;
        if !root.exists() {
            return None;
        }

        let (event_tx, event_rx) = channel::<()>();
        let (stop_tx, stop_rx) = channel::<()>();

        let mut watcher = match RecommendedWatcher::new(
            move |result: notify::Result<Event>| {
                if result.is_ok() {
                    // A filesystem event is a hint, not a fact: the index
                    // re-scans and decides. Signalling every event would make
                    // a busy directory noisy, so only the fact that
                    // something happened is forwarded.
                    let _ = event_tx.send(());
                }
            },
            Config::default(),
        ) {
            Ok(watcher) => watcher,
            Err(error) => {
                crate::logging::warn("session", &format!("watcher not created: {error}"));
                return None;
            }
        };

        if let Err(error) = watcher.watch(&root, RecursiveMode::Recursive) {
            crate::logging::warn("session", &format!("watcher not subscribed: {error}"));
            return None;
        }

        std::thread::Builder::new()
            .name("session-watcher".into())
            .spawn(move || {
                // Debounce: a session write touches several files, and a burst
                // of events should cost one refresh, not one per file.
                let mut pending = false;
                loop {
                    let timeout = if pending {
                        Duration::from_millis(300)
                    } else {
                        Duration::from_millis(500)
                    };
                    match event_rx.recv_timeout(timeout) {
                        Ok(()) => pending = true,
                        Err(RecvTimeoutError::Timeout) => {
                            if pending {
                                pending = false;
                                on_change();
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    if stop_rx.try_recv().is_ok() {
                        break;
                    }
                }
            })
            .ok()?;

        Some(Self {
            stop: stop_tx,
            _watcher: Box::new(watcher),
        })
    }
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}
