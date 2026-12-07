//! Generation counters for runtime processes.
//!
//! Every process incarnation carries a generation. Frames read from an older
//! incarnation are dropped rather than applied to the current session state
//! (the "late ready from the previous process" failure mode).

use std::sync::atomic::{AtomicU64, Ordering};

/// Monotonic generation counter, starting at 0 for "not started yet".
#[derive(Debug, Default)]
pub struct GenerationCounter {
    current: AtomicU64,
}

impl GenerationCounter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve the next generation. Returns the new current value.
    pub fn bump(&self) -> u64 {
        self.current.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current(&self) -> u64 {
        self.current.load(Ordering::SeqCst)
    }

    /// Is a frame stamped with `incoming` from the current incarnation?
    ///
    /// Generation 0 means "no process has started yet", so nothing is accepted.
    pub fn accepts(&self, incoming: u64) -> bool {
        incoming != 0 && incoming == self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_current_generation() {
        let counter = GenerationCounter::new();
        assert_eq!(counter.current(), 0);
        assert!(
            !counter.accepts(0),
            "nothing is accepted before the first spawn"
        );

        assert_eq!(counter.bump(), 1);
        assert!(counter.accepts(1));
        assert!(
            !counter.accepts(0),
            "stale frames from the old process are dropped"
        );
    }

    #[test]
    fn generations_are_monotonic() {
        let counter = GenerationCounter::new();
        let generations: Vec<u64> = (0..5).map(|_| counter.bump()).collect();
        assert_eq!(generations, vec![1, 2, 3, 4, 5]);
    }
}
