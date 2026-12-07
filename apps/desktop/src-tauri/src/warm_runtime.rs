//! A runtime that is already running when the first session is opened.
//!
//! Starting OMP takes ~1.1 s (it boots Node) and the handshake another moment,
//! so a cold open leaves the conversation view waiting. But the process is
//! reusable: `switch_session` moves it to a different session in **0.25 s**, and
//! `--session-id` can be omitted entirely at launch.
//!
//! So the shell starts one adapter as soon as the window exists and hands it to
//! the first `open_session`. Later sessions reuse their own adapter, which is
//! already warm after the first turn.
//!
//! The pool is deliberately shallow — one spare — because each OMP process is a
//! Node runtime, and a pool that grows is a memory leak with good intentions.

use std::sync::{Arc, Mutex};

use minds_runtime::RuntimeAdapter;

use crate::session::AdapterFactory;

/// One pre-started adapter, plus the factory that can replace it.
pub struct WarmRuntime {
    factory: AdapterFactory,
    ready: Arc<Mutex<Option<Box<dyn RuntimeAdapter>>>>,
    /// True while the background thread is still constructing it.
    starting: Arc<Mutex<bool>>,
}

impl WarmRuntime {
    /// Start warming immediately on a background thread.
    ///
    /// `factory` is the same one `open_session` would use, so the adapter is
    /// indistinguishable from one created on demand — that is the point: the
    /// pool must not become a second code path with its own bugs.
    pub fn start(factory: AdapterFactory) -> Self {
        let ready: Arc<Mutex<Option<Box<dyn RuntimeAdapter>>>> = Arc::new(Mutex::new(None));
        let starting = Arc::new(Mutex::new(true));

        let warm_factory = Arc::clone(&factory);
        let warm_ready = Arc::clone(&ready);
        let warm_starting = Arc::clone(&starting);
        std::thread::Builder::new()
            .name("runtime-warmup".into())
            .spawn(move || {
                // A failure is not fatal: `take` falls back to the factory, and
                // the user sees the same error they would have seen anyway.
                match warm_factory() {
                    Ok(adapter) => {
                        if let Ok(mut slot) = warm_ready.lock() {
                            *slot = Some(adapter);
                        }
                    }
                    Err(_) => {}
                }
                if let Ok(mut flag) = warm_starting.lock() {
                    *flag = false;
                }
            })
            .ok();

        Self {
            factory,
            ready,
            starting,
        }
    }

    /// Take the warm adapter, or build one now.
    ///
    /// The adapter is consumed: a `RuntimeAdapter` carries its event stream and
    /// a session owns exactly one. Taking it means the pool is empty afterwards,
    /// which is correct — warming a second process nobody asked for would trade
    /// the user's memory for a latency they may never pay.
    pub fn take(&self) -> Result<Box<dyn RuntimeAdapter>, crate::session::SessionError> {
        // Wait for the background start to finish, but only briefly: if it is
        // still loading after a second it is no faster than starting fresh, and
        // blocking here would be worse than the latency it saves.
        for _ in 0..100 {
            let still_starting = self.starting.lock().map(|flag| *flag).unwrap_or(false);
            if !still_starting {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        if let Ok(mut slot) = self.ready.lock()
            && let Some(adapter) = slot.take()
        {
            return Ok(adapter);
        }
        (self.factory)()
    }

    /// Whether an adapter is already waiting.
    ///
    /// Only the tests ask: production code takes the adapter and does not care
    /// whether it was warm, because the fallback is the cold path either way.
    #[cfg(test)]
    pub fn is_ready(&self) -> bool {
        self.ready
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(false)
    }
}

/// A warm adapter is shared across the IPC thread and the session thread.
///
/// `Mutex<Box<dyn RuntimeAdapter>>` is already `Send + Sync` because the trait
/// requires `Send`; this alias exists so call sites read as one thing.
pub type SharedWarmRuntime = Arc<WarmRuntime>;

#[cfg(test)]
mod tests {
    use super::*;
    use minds_runtime::adapter::RuntimeError;
    use minds_runtime::domain::{HostCommand, RuntimeDescriptor};
    use std::sync::mpsc::Receiver;

    /// A stand-in adapter that records whether it was ever created.
    struct Probe {
        descriptor: RuntimeDescriptor,
        created: Arc<Mutex<usize>>,
    }

    impl RuntimeAdapter for Probe {
        fn descriptor(&self) -> &RuntimeDescriptor {
            &self.descriptor
        }
        fn submit(&self, _command: HostCommand) -> Result<(), RuntimeError> {
            Ok(())
        }
        fn take_events(&mut self) -> Option<Receiver<minds_runtime::domain::RuntimeEvent>> {
            None
        }
        fn shutdown(
            &mut self,
            _mode: minds_runtime::adapter::ShutdownMode,
        ) -> Result<(), RuntimeError> {
            Ok(())
        }
    }

    fn descriptor() -> RuntimeDescriptor {
        crate::session::demo_descriptor()
    }

    fn factory(counter: Arc<Mutex<usize>>) -> AdapterFactory {
        Arc::new(move || {
            *counter.lock().expect("counter") += 1;
            Ok(Box::new(Probe {
                descriptor: descriptor(),
                created: Arc::clone(&counter),
            }) as Box<dyn RuntimeAdapter>)
        })
    }

    #[test]
    fn take_returns_the_warm_adapter_without_building_a_second() {
        let counter = Arc::new(Mutex::new(0usize));
        let warm = WarmRuntime::start(factory(Arc::clone(&counter)));
        // Give the background thread a moment to finish.
        for _ in 0..100 {
            if warm.is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _adapter = warm.take().expect("takes");
        assert_eq!(*counter.lock().expect("counter"), 1, "factory ran once");
    }

    /// A warm adapter is consumed: a second take has to build a new one.
    #[test]
    fn a_second_take_builds_a_fresh_adapter() {
        let counter = Arc::new(Mutex::new(0usize));
        let warm = WarmRuntime::start(factory(Arc::clone(&counter)));
        for _ in 0..100 {
            if warm.is_ready() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _first = warm.take().expect("takes");
        let _second = warm.take().expect("takes again");
        assert_eq!(*counter.lock().expect("counter"), 2);
    }

    /// A failed warm start must not break `take`; the caller gets the same error
    /// a cold start would have produced.
    #[test]
    fn a_failed_warm_start_falls_back_to_the_factory() {
        let warm = WarmRuntime::start(Arc::new(|| {
            Err(crate::session::SessionError::Runtime("nope".into()))
        }));
        assert!(warm.take().is_err());
    }
}
