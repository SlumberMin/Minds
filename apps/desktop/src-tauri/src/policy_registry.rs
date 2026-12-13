//! Session-id -> (SessionPolicy, EvidenceObserver) registry so the submit
//! command can reach the observer created at `open_session` time without
//! threading state through every command.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::evidence_observer::EvidenceObserver;
use crate::policy_inject::SessionPolicy;

#[derive(Default, Clone)]
pub struct PolicyRegistry {
    inner: Arc<Mutex<HashMap<String, (SessionPolicy, EvidenceObserver)>>>,
}

/// Handle stored as Tauri managed state.
#[allow(dead_code)]
pub type SharedRegistry = PolicyRegistry;

impl PolicyRegistry {
    pub fn insert(&self, session_id: &str, policy: SessionPolicy, observer: EvidenceObserver) {
        if let Ok(mut map) = self.inner.lock() {
            map.insert(session_id.to_string(), (policy, observer));
        }
    }

    pub fn get(&self, session_id: &str) -> Option<(SessionPolicy, EvidenceObserver)> {
        self.inner
            .lock()
            .ok()
            .and_then(|m| m.get(session_id).cloned())
    }

    pub fn remove(&self, session_id: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(session_id);
        }
    }

    pub fn observer_for(&self, root: &std::path::Path) -> Option<EvidenceObserver> {
        let observers: Vec<_> = self
            .inner
            .lock()
            .ok()?
            .values()
            .map(|(_, o)| o.clone())
            .collect();
        let mut found = observers.into_iter().filter(|o| o.active_in(root));
        let first = found.next()?;
        if found.next().is_none() {
            Some(first)
        } else {
            None
        }
    }
}
