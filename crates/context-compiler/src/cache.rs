//! Prompt-cache awareness (roadmap Phase 2).
//!
//! Providers discount the *prefix* of a prompt when requests repeat it
//! verbatim. The compiler's stable parts — the system instructions, the
//! policy layer, the task contract — are identical across a session's turns,
//! so they belong at the front and in a fixed order; only the per-turn
//! compiled context (repo map, memory hits) changes. This module names that
//! order and tracks whether the previous turn's prefix is byte-identical to
//! the current one, which is what makes a cache hit possible at all.
//!
//! Honesty constraint: a matching prefix here only means the bytes are the
//! same. Whether the provider actually served them from cache is observable
//! only through usage counters (`cache_read_tokens` on generation spans);
//! this module never claims a hit it cannot see.

/// The cacheable prefix sections, in wire order. Everything before the
/// per-turn compiled context must stay byte-stable across turns for a prefix
/// cache to engage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrefixSection {
    /// System instructions (base prompt + policy layer). Set once per session.
    SystemInstructions,
    /// Task contract block. Changes only when the task changes.
    TaskContract,
    /// Stable workspace facts (identity, conventions), session-scoped.
    WorkspaceFacts,
    /// Per-turn compiled context (repo map, memory). Not cacheable: it moves.
    TurnContext,
}

impl PrefixSection {
    /// Wire order of the sections; lower sorts earlier.
    pub fn order(&self) -> u8 {
        match self {
            Self::SystemInstructions => 0,
            Self::TaskContract => 1,
            Self::WorkspaceFacts => 2,
            Self::TurnContext => 3,
        }
    }

    /// Whether this section is expected to be byte-identical across turns.
    pub fn cacheable(&self) -> bool {
        !matches!(self, Self::TurnContext)
    }
}

/// The sections of one assembled prompt, with their texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledPrompt {
    pub sections: Vec<(PrefixSection, String)>,
}

impl AssembledPrompt {
    /// Concatenate cacheable sections in canonical order.
    pub fn stable_prefix(&self) -> String {
        self.sections
            .iter()
            .filter(|(section, _)| section.cacheable())
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether this prompt's stable prefix is byte-identical to `previous`.
    /// A `false` here means the provider cannot reuse the cached prefix even
    /// if it wanted to — something upstream changed the stable part.
    pub fn prefix_matches(&self, previous: &Self) -> bool {
        self.stable_prefix() == previous.stable_prefix()
    }
}

/// Order sections canonically (stable sort by `PrefixSection::order`), so
/// callers cannot accidentally move the task contract after per-turn blocks.
pub fn order_sections(sections: Vec<(PrefixSection, String)>) -> Vec<(PrefixSection, String)> {
    let mut sections = sections;
    sections.sort_by_key(|(section, _)| section.order());
    sections
}

/// Running cache-prefix tracker for one session.
#[derive(Debug, Default)]
pub struct CacheTracker {
    last_prefix: Option<String>,
    turns: usize,
    stable_turns: usize,
}

impl CacheTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one assembled prompt. Returns whether its stable prefix matched
    /// the previous turn's (`None` on the first turn, when there is nothing to
    /// compare against).
    pub fn observe(&mut self, prompt: &AssembledPrompt) -> Option<bool> {
        let prefix = prompt.stable_prefix();
        let matched = self.last_prefix.as_deref().map(|last| last == prefix);
        if matched == Some(true) {
            self.stable_turns += 1;
        }
        self.last_prefix = Some(prefix);
        self.turns += 1;
        matched
    }

    /// Turns observed so far.
    pub fn turns(&self) -> usize {
        self.turns
    }

    /// Turns whose stable prefix matched their predecessor.
    pub fn stable_turns(&self) -> usize {
        self.stable_turns
    }

    /// Share of comparable turns (all but the first) with a stable prefix,
    /// in `[0, 1]`. `None` until at least two turns were observed.
    pub fn stability(&self) -> Option<f64> {
        if self.turns < 2 {
            return None;
        }
        Some(self.stable_turns as f64 / (self.turns - 1) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(system: &str, contract: &str, turn: &str) -> AssembledPrompt {
        AssembledPrompt {
            sections: order_sections(vec![
                (PrefixSection::TurnContext, turn.to_owned()),
                (PrefixSection::TaskContract, contract.to_owned()),
                (PrefixSection::SystemInstructions, system.to_owned()),
            ]),
        }
    }

    #[test]
    fn sections_are_ordered_canonically() {
        let assembled = prompt("sys", "contract", "turn");
        let kinds: Vec<PrefixSection> = assembled.sections.iter().map(|(s, _)| *s).collect();
        assert_eq!(
            kinds,
            vec![
                PrefixSection::SystemInstructions,
                PrefixSection::TaskContract,
                PrefixSection::TurnContext
            ]
        );
    }

    #[test]
    fn stable_prefix_excludes_turn_context() {
        let a = prompt("sys", "contract", "turn-1");
        let b = prompt("sys", "contract", "turn-2-with-different-memory");
        assert!(a.prefix_matches(&b));

        let c = prompt("sys-changed", "contract", "turn-1");
        assert!(!a.prefix_matches(&c));
    }

    #[test]
    fn tracker_counts_stability() {
        let mut tracker = CacheTracker::new();
        assert_eq!(tracker.observe(&prompt("sys", "c", "t1")), None);
        assert_eq!(tracker.observe(&prompt("sys", "c", "t2")), Some(true));
        assert_eq!(tracker.observe(&prompt("sys2", "c", "t3")), Some(false));
        assert_eq!(tracker.turns(), 3);
        assert_eq!(tracker.stable_turns(), 1);
        assert_eq!(tracker.stability(), Some(0.5));
    }
}
