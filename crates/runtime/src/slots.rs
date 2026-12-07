//! Session slot table: at most one owner per session id.
//!
//! Mirrors the `sidecar-pool` behaviour in omp GUI: opening a session claims a
//! slot, closing releases every slot the process held, and a second opener is
//! told who holds it instead of silently double-running the session.

use std::collections::HashMap;

pub type ProcessId = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotOwner {
    pub process_id: ProcessId,
    /// Generation of the process, so a restarted process can reclaim its slot.
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotError {
    /// Another live process owns the session.
    Occupied(SlotOwner),
}

#[derive(Debug, Default)]
pub struct SessionSlots {
    owners: HashMap<String, SlotOwner>,
}

impl SessionSlots {
    pub fn new() -> Self {
        Self::default()
    }

    /// Try to claim `session_id` for a process.
    ///
    /// Re-claiming by the same process id is a no-op (idempotent open), and a
    /// newer generation of the same process replaces an older claim.
    pub fn claim(
        &mut self,
        session_id: &str,
        process_id: ProcessId,
        generation: u64,
    ) -> Result<(), SlotError> {
        match self.owners.get(session_id) {
            Some(owner) if owner.process_id != process_id => {
                Err(SlotError::Occupied(owner.clone()))
            }
            Some(owner) if owner.generation > generation => Err(SlotError::Occupied(owner.clone())),
            _ => {
                self.owners.insert(
                    session_id.to_string(),
                    SlotOwner {
                        process_id,
                        generation,
                    },
                );
                Ok(())
            }
        }
    }

    /// Release every slot held by a process (process exit path).
    pub fn release_process(&mut self, process_id: ProcessId) {
        self.owners
            .retain(|_, owner| owner.process_id != process_id);
    }

    pub fn release(&mut self, session_id: &str) {
        self.owners.remove(session_id);
    }

    pub fn owner(&self, session_id: &str) -> Option<&SlotOwner> {
        self.owners.get(session_id)
    }

    pub fn held(&self) -> impl Iterator<Item = (&String, &SlotOwner)> {
        self.owners.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_claim_wins_and_second_is_rejected() {
        let mut slots = SessionSlots::new();
        assert_eq!(slots.claim("s1", 1, 1), Ok(()));
        assert_eq!(
            slots.claim("s1", 2, 1),
            Err(SlotError::Occupied(SlotOwner {
                process_id: 1,
                generation: 1
            }))
        );
    }

    #[test]
    fn same_process_reclaims_idempotently() {
        let mut slots = SessionSlots::new();
        assert_eq!(slots.claim("s1", 1, 1), Ok(()));
        assert_eq!(slots.claim("s1", 1, 1), Ok(()));
        assert_eq!(slots.held().count(), 1);
    }

    #[test]
    fn newer_generation_replaces_older_claim_of_same_process() {
        let mut slots = SessionSlots::new();
        assert_eq!(slots.claim("s1", 1, 1), Ok(()));
        assert_eq!(slots.claim("s1", 1, 2), Ok(()));
        assert_eq!(slots.owner("s1").map(|owner| owner.generation), Some(2));
    }

    #[test]
    fn stale_generation_cannot_steal_the_slot() {
        let mut slots = SessionSlots::new();
        assert_eq!(slots.claim("s1", 1, 5), Ok(()));
        assert!(matches!(
            slots.claim("s1", 1, 4),
            Err(SlotError::Occupied(_))
        ));
    }

    #[test]
    fn process_exit_releases_all_its_slots() {
        let mut slots = SessionSlots::new();
        slots.claim("s1", 1, 1).unwrap();
        slots.claim("s2", 1, 1).unwrap();
        slots.claim("s3", 2, 1).unwrap();
        slots.release_process(1);
        assert_eq!(slots.held().count(), 1);
        assert!(slots.owner("s3").is_some());
    }
}
