use super::*;
use crate::approval::PendingApprovals;
use crate::policy_registry::PolicyRegistry;
use std::sync::mpsc::Receiver;

pub(super) struct Closing {
    pending: PendingApprovals,
    registry: PolicyRegistry,
    waiters: Vec<Sender<()>>,
}

/// Reserve before taking a warm process or launching a new one. A failed
/// factory, thread spawn or unwinding worker must also return its slot.
pub(crate) struct SessionLease {
    pub(super) id: String,
    manager: SessionManager,
}

impl Drop for SessionLease {
    fn drop(&mut self) {
        self.manager.forget(&self.id);
    }
}

impl SessionManager {
    pub(crate) fn reserve(&self, id: &str) -> Result<SessionLease, SessionError> {
        let mut inner = self.inner.lock().expect("session manager lock");
        if inner.sessions.get(id).is_some_and(|s| s.closing.is_some()) {
            return Err(SessionError::Runtime("会话正在关闭，请稍后重试。".into()));
        }
        if inner.slots.owner(id).is_none() && inner.slots.held().count() >= 6 {
            return Err(SessionError::Runtime(
                "最多同时打开 6 个对话，请先关闭一个。".into(),
            ));
        }
        let process_id = inner.next_process_id;
        inner.next_process_id += 1;
        inner
            .slots
            .claim(id, process_id, 1)
            .map_err(|SlotError::Occupied(_)| SessionError::AlreadyOpen {
                session_id: id.to_owned(),
            })?;
        Ok(SessionLease {
            id: id.to_owned(),
            manager: self.clone(),
        })
    }

    /// Bind the stop and its acknowledgement to the same worker before yielding.
    pub(crate) fn begin_close(
        &self,
        session_id: &str,
        pending: PendingApprovals,
        registry: PolicyRegistry,
    ) -> Result<Receiver<()>, SessionError> {
        let (done, exit) = channel();
        let mut inner = self.inner.lock().expect("session manager lock");
        let session = inner
            .sessions
            .get_mut(session_id)
            .ok_or(SessionError::UnknownSession)?;
        let closing = session.closing.get_or_insert_with(|| {
            // A disconnected receiver means the worker is already winding down.
            let _ = session.controls.send(Control::Stop(ShutdownMode::Graceful));
            Closing {
                pending,
                registry,
                waiters: Vec::new(),
            }
        });
        closing.waiters.push(done);
        Ok(exit)
    }

    pub(super) fn forget(&self, session_id: &str) {
        // Keep the slot claimed and accept concurrent waiters throughout cleanup.
        let mut inner = self.inner.lock().expect("session manager lock");
        if let Some(close) = inner
            .sessions
            .get(session_id)
            .and_then(|s| s.closing.as_ref())
        {
            let pending = close.pending.clone();
            let registry = close.registry.clone();
            drop(inner);
            pending.forget_session(session_id);
            registry.remove(session_id);
            inner = self.inner.lock().expect("session manager lock");
        }
        let session = inner.sessions.remove(session_id);
        inner.slots.release(session_id);
        drop(inner);
        if let Some(close) = session.and_then(|s| s.closing) {
            for waiter in close.waiters {
                let _ = waiter.send(());
            }
        }
    }
}
