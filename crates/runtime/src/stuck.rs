//! Stuck-agent detection (task 2.12, OpenHands' five patterns).
//!
//! Watches the domain event stream and notices loops that a model can get
//! trapped in. It deliberately does **not** abort: a false positive that kills a
//! turn is far worse than a notice the user can ignore. Each detection emits one
//! notice and then stays quiet for that pattern until the situation changes,
//! so a stuck loop does not flood the transcript.
//!
//! Thresholds are configuration, not constants, because the right number is
//! model- and task-dependent.

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};

use crate::domain::RuntimeEvent;

/// Thresholds for every pattern. Defaults follow the implementation notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StuckConfig {
    /// Identical tool + arguments this many times in a row.
    pub identical_calls: usize,
    /// Same tool returning errors this many times in a row.
    pub error_loop: usize,
    /// Window used for A/B alternation; the pattern is ABABAB over 6 calls.
    pub alternation_window: usize,
    /// Consecutive assistant-only turns before reporting a monologue.
    pub monologue_turns: usize,
    /// Compactions within `compaction_window` that count as a loop.
    pub compactions: usize,
    pub compaction_window: usize,
}

impl Default for StuckConfig {
    fn default() -> Self {
        Self {
            identical_calls: 4,
            error_loop: 3,
            alternation_window: 6,
            monologue_turns: 6,
            compactions: 3,
            compaction_window: 60,
        }
    }
}

/// Which loop was detected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StuckPattern {
    /// The same call repeated verbatim.
    IdenticalCall { tool: String, count: usize },
    /// The same tool failing repeatedly.
    ErrorLoop { tool: String, count: usize },
    /// Two calls alternating.
    Alternation { first: String, second: String },
    /// Assistant text only, no tools, no user input.
    Monologue { turns: usize },
    /// Repeated context compaction.
    CompactionLoop { count: usize },
}

impl StuckPattern {
    /// A message the user can act on: it says what is happening, not just that
    /// something is wrong.
    pub fn message(&self) -> String {
        match self {
            Self::IdenticalCall { tool, count } => {
                format!("同一个工具调用（{tool}）已连续出现 {count} 次，可能陷入了循环。")
            }
            Self::ErrorLoop { tool, count } => {
                format!("工具 {tool} 连续失败 {count} 次且错误相似，可能无法通过重试解决。")
            }
            Self::Alternation { first, second } => {
                format!("调用在 {first} 与 {second} 之间来回切换，可能是死循环。")
            }
            Self::Monologue { turns } => {
                format!("助手已连续输出 {turns} 轮而没有调用工具，可能偏离了任务。")
            }
            Self::CompactionLoop { count } => {
                format!("最近连续触发 {count} 次上下文压缩，可能陷入了压缩循环。")
            }
        }
    }

    /// Stable tag for grouping.
    pub fn code(&self) -> &'static str {
        match self {
            Self::IdenticalCall { .. } => "stuck.identical-call",
            Self::ErrorLoop { .. } => "stuck.error-loop",
            Self::Alternation { .. } => "stuck.alternation",
            Self::Monologue { .. } => "stuck.monologue",
            Self::CompactionLoop { .. } => "stuck.compaction",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CallRecord {
    tool: String,
    /// Hash of the normalised arguments.
    args_hash: u64,
    failed: bool,
    error_key: Option<u64>,
}

/// Normalise tool arguments for comparison: the key order of a JSON object must
/// not matter, or the same call would look different on every retry.
fn normalise(value: &serde_json::Value) -> String {
    fn canonical(value: &serde_json::Value, out: &mut String) {
        match value {
            serde_json::Value::Object(map) => {
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                out.push('{');
                for key in keys {
                    out.push_str(key);
                    out.push(':');
                    if let Some(inner) = map.get(key) {
                        canonical(inner, out);
                    }
                    out.push(',');
                }
                out.push('}');
            }
            serde_json::Value::Array(items) => {
                out.push('[');
                for item in items {
                    canonical(item, out);
                    out.push(',');
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    canonical(value, &mut out);
    out
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Watches events and reports loops.
#[derive(Debug)]
pub struct StuckDetector {
    config: StuckConfig,
    calls: VecDeque<CallRecord>,
    /// Turns since the last tool call or user message.
    assistant_only_turns: usize,
    /// Indices of recent compactions within the window.
    compactions: VecDeque<usize>,
    /// Index incremented per event that counts as activity.
    cursor: usize,
    /// Patterns already reported; cleared when the situation changes.
    reported: Vec<String>,
}

impl Default for StuckDetector {
    fn default() -> Self {
        Self::new(StuckConfig::default())
    }
}

impl StuckDetector {
    pub fn new(config: StuckConfig) -> Self {
        Self {
            config,
            calls: VecDeque::new(),
            assistant_only_turns: 0,
            compactions: VecDeque::new(),
            cursor: 0,
            reported: Vec::new(),
        }
    }

    /// Feed one event. Returns a pattern when it should be reported.
    ///
    /// A pattern is reported once per occurrence: the same pattern is not
    /// repeated until the stream returns to a healthy state, which is what keeps
    /// a stuck loop from producing one notice per event.
    pub fn observe(&mut self, event: &RuntimeEvent) -> Option<StuckPattern> {
        match event {
            RuntimeEvent::ToolCall { event } => {
                if event.phase == crate::domain::ToolCallPhase::Finished {
                    let error_key = event
                        .error
                        .as_deref()
                        .map(|error| hash_of(&normalise_error(error)));
                    self.calls.push_back(CallRecord {
                        tool: event.tool.clone(),
                        args_hash: event
                            .input
                            .as_ref()
                            .map(|input| hash_of(&normalise(input)))
                            .unwrap_or(0),
                        failed: event.error.is_some(),
                        error_key,
                    });
                    // Keep a bounded window; the longest pattern needs 6.
                    let keep = self
                        .config
                        .alternation_window
                        .max(self.config.identical_calls);
                    while self.calls.len() > keep {
                        self.calls.pop_front();
                    }
                    // A tool call is not a monologue.
                    self.assistant_only_turns = 0;
                }
            }
            RuntimeEvent::MessageUpdated {
                role: crate::domain::MessageRole::User,
                ..
            } => {
                self.assistant_only_turns = 0;
                // A user turn is a healthy reset.
                self.reported.clear();
            }
            RuntimeEvent::TurnYielded { .. } => {
                self.assistant_only_turns += 1;
            }
            RuntimeEvent::Unknown { wire_type, .. } if wire_type == "auto_compaction_start" => {
                self.compactions.push_back(self.cursor);
                while let Some(oldest) = self.compactions.front()
                    && self.cursor.saturating_sub(*oldest) > self.config.compaction_window
                {
                    self.compactions.pop_front();
                }
            }
            _ => {}
        }
        self.cursor += 1;

        let detected = self.detect();
        if let Some(pattern) = &detected {
            let code = pattern.code().to_string();
            if self.reported.contains(&code) {
                return None;
            }
            self.reported.push(code);
        }
        detected
    }

    fn detect(&self) -> Option<StuckPattern> {
        // 1. The same call, verbatim, repeatedly.
        if let Some(pattern) = self.identical(StuckPatternTag::Identical) {
            return Some(pattern);
        }
        // 2. The same tool failing with similar errors.
        if let Some(pattern) = self.identical(StuckPatternTag::Error) {
            return Some(pattern);
        }
        // 3. Two calls alternating.
        if let Some((first, second)) = self.alternation() {
            return Some(StuckPattern::Alternation { first, second });
        }
        // 4. Assistant monologue.
        if self.assistant_only_turns >= self.config.monologue_turns {
            return Some(StuckPattern::Monologue {
                turns: self.assistant_only_turns,
            });
        }
        // 5. Compaction loop.
        if self.compactions.len() >= self.config.compactions {
            return Some(StuckPattern::CompactionLoop {
                count: self.compactions.len(),
            });
        }
        None
    }

    fn identical(&self, tag: StuckPatternTag) -> Option<StuckPattern> {
        let needed = match tag {
            StuckPatternTag::Identical => self.config.identical_calls,
            StuckPatternTag::Error => self.config.error_loop,
        };
        if self.calls.len() < needed {
            return None;
        }
        let tail: Vec<_> = self.calls.iter().rev().take(needed).collect();
        let first = tail.first()?;

        let same = tail.iter().all(|call| match tag {
            StuckPatternTag::Identical => {
                call.tool == first.tool && call.args_hash == first.args_hash && !call.failed
            }
            // Errors also need a similar message: the same tool failing for
            // different reasons is progress, not a loop.
            StuckPatternTag::Error => {
                call.tool == first.tool
                    && call.failed
                    && first.failed
                    && call.error_key == first.error_key
            }
        });
        if !same {
            return None;
        }
        Some(match tag {
            StuckPatternTag::Identical => StuckPattern::IdenticalCall {
                tool: first.tool.clone(),
                count: needed,
            },
            StuckPatternTag::Error => StuckPattern::ErrorLoop {
                tool: first.tool.clone(),
                count: needed,
            },
        })
    }

    /// ABABAB over the alternation window.
    fn alternation(&self) -> Option<(String, String)> {
        let window = self.config.alternation_window;
        if self.calls.len() < window {
            return None;
        }
        let tail: Vec<_> = self.calls.iter().rev().take(window).collect::<Vec<_>>();
        let a = *tail.first()?;
        let b = *tail.get(1)?;
        // The pair must differ, or this is the identical-call pattern.
        if a.tool == b.tool && a.args_hash == b.args_hash {
            return None;
        }
        let alternates = tail.iter().enumerate().all(|(index, call)| {
            let expected = if index % 2 == 0 { a } else { b };
            call.tool == expected.tool && call.args_hash == expected.args_hash
        });
        alternates.then(|| (a.tool.clone(), b.tool.clone()))
    }
}

#[derive(Clone, Copy)]
enum StuckPatternTag {
    Identical,
    Error,
}

/// Collapse an error message so "attempt 1 of 3" and "attempt 2 of 3" compare
/// equal: only the shape matters for loop detection.
fn normalise_error(error: &str) -> String {
    error
        .split_whitespace()
        .map(|word| {
            if word
                .chars()
                .all(|character| character.is_ascii_digit() || character == '.')
            {
                "#"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{MessagePatch, MessageRole, ToolCallEvent, ToolCallPhase, TurnStatus};
    use serde_json::json;

    fn call(tool: &str, args: serde_json::Value, error: Option<&str>) -> RuntimeEvent {
        RuntimeEvent::ToolCall {
            event: ToolCallEvent {
                call_id: format!("c-{tool}"),
                phase: ToolCallPhase::Finished,
                tool: tool.into(),
                input: Some(args),
                output: None,
                exit_code: None,
                error: error.map(str::to_owned),
            },
        }
    }

    fn yield_turn() -> RuntimeEvent {
        RuntimeEvent::TurnYielded {
            turn_id: "t".into(),
            status: TurnStatus::Completed,
            usage: None,
        }
    }

    fn user() -> RuntimeEvent {
        RuntimeEvent::MessageUpdated {
            message_id: "m".into(),
            role: MessageRole::User,
            patch: MessagePatch::default(),
        }
    }

    #[test]
    fn four_identical_calls_report_a_loop() {
        let mut detector = StuckDetector::default();
        let mut seen = None;
        for index in 0..4 {
            seen = detector.observe(&call("shell", json!({ "command": "ls" }), None));
            if index < 3 {
                assert!(seen.is_none(), "should not report before the threshold");
            }
        }
        assert!(matches!(
            seen,
            Some(StuckPattern::IdenticalCall { ref tool, count: 4 }) if tool == "shell"
        ));
    }

    #[test]
    fn argument_key_order_does_not_defeat_the_check() {
        let mut detector = StuckDetector::default();
        for _ in 0..3 {
            detector.observe(&call("shell", json!({ "a": 1, "b": 2 }), None));
        }
        let last = detector.observe(&call("shell", json!({ "b": 2, "a": 1 }), None));
        assert!(last.is_some(), "reordered keys are the same call");
    }

    #[test]
    fn a_different_argument_resets_the_loop() {
        let mut detector = StuckDetector::default();
        detector.observe(&call("shell", json!({ "command": "ls" }), None));
        detector.observe(&call("shell", json!({ "command": "ls" }), None));
        detector.observe(&call("shell", json!({ "command": "pwd" }), None));
        let last = detector.observe(&call("shell", json!({ "command": "ls" }), None));
        assert!(last.is_none());
    }

    #[test]
    fn three_similar_errors_report_a_loop() {
        let mut detector = StuckDetector::default();
        let mut seen = None;
        for index in 1..=3 {
            seen = detector.observe(&call(
                "shell",
                json!({ "command": "make" }),
                Some(&format!("build failed at line {index}")),
            ));
        }
        assert!(matches!(
            seen,
            Some(StuckPattern::ErrorLoop { ref tool, count: 3 }) if tool == "shell"
        ));
    }

    #[test]
    fn different_errors_are_not_a_loop() {
        let mut detector = StuckDetector::default();
        detector.observe(&call("shell", json!({}), Some("not found")));
        detector.observe(&call("shell", json!({}), Some("permission denied")));
        let last = detector.observe(&call("shell", json!({}), Some("timeout")));
        assert!(last.is_none(), "different failures are progress");
    }

    #[test]
    fn six_alternating_calls_report_a_ping_pong() {
        let mut detector = StuckDetector::default();
        let mut seen = None;
        for index in 0..6 {
            let event = if index % 2 == 0 {
                call("read", json!({ "path": "a" }), None)
            } else {
                call("write", json!({ "path": "a" }), None)
            };
            seen = detector.observe(&event);
        }
        assert!(matches!(seen, Some(StuckPattern::Alternation { .. })));
    }

    #[test]
    fn repeated_identical_calls_are_not_reported_as_alternation() {
        // Three of A then three of B is not ABAB; the identical check owns AAAA.
        let mut detector = StuckDetector::default();
        for _ in 0..3 {
            detector.observe(&call("a", json!({}), None));
        }
        for _ in 0..3 {
            detector.observe(&call("b", json!({}), None));
        }
        assert!(!matches!(
            detector.detect(),
            Some(StuckPattern::Alternation { .. })
        ));
    }

    #[test]
    fn consecutive_assistant_turns_report_a_monologue() {
        let mut detector = StuckDetector::default();
        let mut seen = None;
        for _ in 0..6 {
            seen = detector.observe(&yield_turn());
        }
        assert!(matches!(seen, Some(StuckPattern::Monologue { turns: 6 })));
    }

    #[test]
    fn a_tool_call_breaks_the_monologue() {
        let mut detector = StuckDetector::default();
        for _ in 0..5 {
            detector.observe(&yield_turn());
        }
        detector.observe(&call("shell", json!({}), None));
        let next = detector.observe(&yield_turn());
        assert!(next.is_none());
    }

    #[test]
    fn a_user_message_resets_the_monologue() {
        let mut detector = StuckDetector::default();
        for _ in 0..5 {
            detector.observe(&yield_turn());
        }
        detector.observe(&user());
        for _ in 0..5 {
            assert!(detector.observe(&yield_turn()).is_none());
        }
    }

    #[test]
    fn repeated_compactions_report_a_loop() {
        let mut detector = StuckDetector::default();
        let mut seen = None;
        for _ in 0..3 {
            seen = detector.observe(&RuntimeEvent::Unknown {
                wire_type: "auto_compaction_start".into(),
                payload: serde_json::Value::Null,
            });
        }
        assert!(matches!(
            seen,
            Some(StuckPattern::CompactionLoop { count: 3 })
        ));
    }

    #[test]
    fn the_same_pattern_is_reported_once() {
        let mut detector = StuckDetector::default();
        for _ in 0..4 {
            detector.observe(&call("shell", json!({ "c": 1 }), None));
        }
        // Continuing to repeat the call must not produce another notice.
        for _ in 0..4 {
            assert!(
                detector
                    .observe(&call("shell", json!({ "c": 1 }), None))
                    .is_none()
            );
        }
    }

    #[test]
    fn every_pattern_has_an_actionable_message() {
        let patterns = [
            StuckPattern::IdenticalCall {
                tool: "shell".into(),
                count: 4,
            },
            StuckPattern::ErrorLoop {
                tool: "shell".into(),
                count: 3,
            },
            StuckPattern::Alternation {
                first: "a".into(),
                second: "b".into(),
            },
            StuckPattern::Monologue { turns: 6 },
            StuckPattern::CompactionLoop { count: 3 },
        ];
        for pattern in patterns {
            let message = pattern.message();
            assert!(message.chars().count() > 10, "{message}");
            assert!(
                !message.contains("error"),
                "no bare 'error' wording: {message}"
            );
            assert!(pattern.code().starts_with("stuck."));
        }
    }
}
