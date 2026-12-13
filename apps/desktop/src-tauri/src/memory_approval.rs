//! Memory write approval (ADR-0029). Candidates come only from explicit
//! "记住：" lines in the user's own prompt; each one is judged by the single
//! decision function (S8, ADR-0018) and, on `Ask`, shown as a host-owned
//! Confirm card. Nothing reaches disk until the user accepts the card.
//!
//! The user can flip "本会话都允许" on any memory card to auto-approve all
//! future memory candidates in this session without showing more cards.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use minds_memory::extract::{Candidate, extract};
use minds_memory::{MemoryDraft, MemoryStore, Scope};
use minds_runtime::approval::PathDecision;
use minds_runtime::approval::decide::{DecisionInput, decide};
use minds_runtime::domain::{UiAnswer, UiRequest};

/// Request ids of cards this module owns; never forwarded to a runtime.
pub const REQUEST_PREFIX: &str = "mem-approval-";

#[derive(Clone, Default)]
pub struct MemoryApprovals {
    pending: Arc<Mutex<HashMap<String, (Scope, Candidate)>>>,
    /// When true, all future candidates in this session are auto-approved.
    session_override: Arc<Mutex<bool>>,
}

/// What the decision function says about an auto-extracted memory write.
fn verdict() -> PathDecision {
    decide(&DecisionInput {
        annotation: Some((PathDecision::Ask, "自动提取的记忆需要确认".into())),
        ..DecisionInput::default()
    })
    .decision
}

impl MemoryApprovals {
    pub fn owns(request_id: &str) -> bool {
        request_id.starts_with(REQUEST_PREFIX)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.pending
            .lock()
            .is_ok_and(|items| items.contains_key(id))
    }

    pub fn reset(&self) {
        self.set_session_override(false);
        if let Ok(mut cards) = self.pending.lock() {
            cards.clear();
        }
    }

    /// Whether session-wide auto-approval is enabled.
    pub fn session_override_enabled(&self) -> bool {
        self.session_override.lock().is_ok_and(|g| *g)
    }

    /// Enable or disable session-wide auto-approval.
    pub fn set_session_override(&self, enabled: bool) {
        if let Ok(mut g) = self.session_override.lock() {
            *g = enabled;
        }
    }

    /// Extract candidates from a user prompt; returns the cards to show.
    /// If session override is enabled, candidates are auto-approved and no
    /// cards are returned.
    pub fn propose(&self, scope: &Scope, user_text: &str, store: &MemoryStore) -> Vec<UiRequest> {
        if verdict() == PathDecision::Deny {
            return Vec::new();
        }
        let mut candidates = extract([user_text]);
        if candidates.is_empty() {
            return Vec::new();
        }
        // Session override: auto-approve all candidates without showing cards.
        if self.session_override_enabled() {
            candidates.retain(|candidate| {
                let draft = MemoryDraft {
                    id: None,
                    title: candidate.title.clone(),
                    body: candidate.body.clone(),
                    invalidate: false,
                };
                // Keep failures visible so a user can retry without retyping.
                store.upsert(scope, draft).is_err()
            });
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut cards = Vec::new();
        let Ok(mut pending) = self.pending.lock() else {
            return cards;
        };
        for candidate in candidates {
            let id = format!(
                "{REQUEST_PREFIX}{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            );
            cards.push(UiRequest::Confirm {
                request_id: id.clone(),
                title: format!("记住这条？{}", candidate.title),
                message: Some(candidate.body.clone()),
                timeout_ms: None,
            });
            pending.insert(id, (scope.clone(), candidate));
        }
        cards
    }

    /// Apply the user's answer. `Some(true)` = written, `Some(false)` =
    /// discarded, `None` = not one of ours (or already answered).
    #[cfg(test)]
    pub fn resolve(&self, store: &MemoryStore, answer: &UiAnswer) -> Option<bool> {
        self.try_resolve(store, answer).ok().flatten()
    }

    pub fn try_resolve(
        &self,
        store: &MemoryStore,
        answer: &UiAnswer,
    ) -> Result<Option<bool>, String> {
        let mut pending = self.pending.lock().map_err(|e| e.to_string())?;
        let Some((scope, candidate)) = pending.get(answer.request_id()) else {
            return Ok(None);
        };
        let accepted = matches!(answer, UiAnswer::Confirm { value: true, .. });
        if !accepted {
            pending.remove(answer.request_id());
            return Ok(Some(false));
        }
        let draft = MemoryDraft {
            id: None,
            title: candidate.title.clone(),
            body: candidate.body.clone(),
            invalidate: false,
        };
        store.upsert(scope, draft).map_err(|e| e.to_string())?;
        pending.remove(answer.request_id());
        Ok(Some(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tag: &str) -> MemoryStore {
        let dir = std::env::temp_dir().join(format!("minds-memapr-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        MemoryStore::new(dir)
    }

    fn id_of(card: &UiRequest) -> String {
        card.request_id().to_string()
    }

    #[test]
    fn only_explicit_lines_become_cards() {
        let a = MemoryApprovals::default();
        let s = store("only");
        assert!(a.propose(&Scope::Global, "帮我改个 bug", &s).is_empty());
        assert_eq!(a.propose(&Scope::Global, "记住：用 bun", &s).len(), 1);
    }

    #[test]
    fn accepted_card_writes_declined_does_not() {
        let a = MemoryApprovals::default();
        let s = store("acc");
        let cards = a.propose(&Scope::Global, "记住：用 bun\n记住：tabs", &s);
        let yes = UiAnswer::Confirm {
            request_id: id_of(&cards[0]),
            value: true,
        };
        let no = UiAnswer::Confirm {
            request_id: id_of(&cards[1]),
            value: false,
        };
        assert!(a.contains(yes.request_id()));
        assert_eq!(a.resolve(&s, &yes), Some(true));
        assert!(!a.contains(yes.request_id()));
        assert_eq!(a.resolve(&s, &no), Some(false));
        assert_eq!(a.resolve(&s, &yes), None, "answered once");
        let all = s.list(&Scope::Global).expect("list");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].body, "用 bun");
    }

    #[test]
    fn session_override_auto_approves_without_cards() {
        let a = MemoryApprovals::default();
        let s = store("override");
        a.set_session_override(true);
        assert!(
            a.propose(&Scope::Global, "记住：用 bun\n记住：tabs", &s)
                .is_empty()
        );
        // Both should be written without showing cards.
        let all = s.list(&Scope::Global).expect("list");
        assert_eq!(all.len(), 2);
    }
}
