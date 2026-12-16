use super::*;
use minds_runtime::RuntimeError;
use std::sync::mpsc::Receiver;

struct SlowDrop {
    adapter: SyntheticAdapter,
    entered: Sender<()>,
    resume: Receiver<()>,
}

impl RuntimeAdapter for SlowDrop {
    fn descriptor(&self) -> &RuntimeDescriptor {
        self.adapter.descriptor()
    }

    fn submit(&self, command: HostCommand) -> Result<(), RuntimeError> {
        self.adapter.submit(command)
    }

    fn take_events(&mut self) -> Option<Receiver<RuntimeEvent>> {
        self.adapter.take_events()
    }

    fn shutdown(&mut self, mode: ShutdownMode) -> Result<(), RuntimeError> {
        self.adapter.shutdown(mode)
    }
}

impl Drop for SlowDrop {
    fn drop(&mut self) {
        let _ = self.entered.send(());
        let _ = self.resume.recv();
    }
}

#[test]
fn close_waits_for_adapter_drop_and_only_releases_its_own_slot() {
    let manager = SessionManager::new();
    let (sink, _) = collector();
    let (entered, dropping) = channel();
    let (resume, gate) = channel();
    let adapter = SlowDrop {
        adapter: SyntheticAdapter::new(script(), Clock::Instant),
        entered,
        resume: gate,
    };
    manager
        .open_with(
            "s1".into(),
            synthetic_factory(),
            Some(Box::new(adapter)),
            None,
            sink.clone(),
            PumpConfig::default(),
        )
        .unwrap();
    let close = |id| {
        manager
            .begin_close(id, Default::default(), Default::default())
            .unwrap()
    };
    let open = |id: &str| {
        manager.open(
            id.into(),
            synthetic_factory(),
            sink.clone(),
            PumpConfig::default(),
        )
    };
    let timeout = Duration::from_secs(5);
    let first = close("s1");
    dropping.recv_timeout(timeout).unwrap();
    assert_eq!(first.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    drop(first);
    let retry = close("s1");
    let concurrent = close("s1");
    assert!(
        matches!(open("s1"), Err(SessionError::Runtime(message)) if message.contains("正在关闭"))
    );
    open("other").unwrap();
    close("other").recv_timeout(timeout).unwrap();

    resume.send(()).unwrap();
    retry.recv_timeout(timeout).unwrap();
    open("s1").expect("immediate reopen");
    concurrent.recv_timeout(timeout).unwrap();
    assert!(manager.snapshot("s1").is_some());
    close("s1").recv_timeout(timeout).unwrap();
}

#[test]
fn twenty_reopens_return_all_slots_and_rejection_never_launches_a_second_adapter() {
    let manager = SessionManager::new();
    let (sink, _) = collector();
    let rejected: AdapterFactory = Arc::new(|| panic!("should already be reserved"));
    let failed: AdapterFactory = Arc::new(|| Err(SessionError::Runtime("startup failed".into())));
    assert!(
        manager
            .open("same".into(), failed, sink.clone(), PumpConfig::default())
            .is_err()
    );
    for _ in 0..20 {
        manager
            .open(
                "same".into(),
                synthetic_factory(),
                sink.clone(),
                PumpConfig::default(),
            )
            .unwrap();
        assert!(matches!(
            manager.open(
                "same".into(),
                rejected.clone(),
                sink.clone(),
                PumpConfig::default()
            ),
            Err(SessionError::AlreadyOpen { .. })
        ));
        manager
            .begin_close("same", Default::default(), Default::default())
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert!(manager.open_sessions().is_empty());
        assert_eq!(manager.inner.lock().unwrap().slots.held().count(), 0);
    }
}

#[test]
fn the_limit_includes_in_flight_opens_and_never_replaces_an_owner() {
    let manager = SessionManager::new();
    let mut leases: Vec<_> = (0..6)
        .map(|i| manager.reserve(&i.to_string()).unwrap())
        .collect();
    assert!(manager.reserve("extra").is_err());
    assert!(matches!(
        manager.reserve("1"),
        Err(SessionError::AlreadyOpen { .. })
    ));
    leases.pop();
    assert!(manager.reserve("extra").is_ok());
}
