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

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use crate::domain::{RuntimeEvent, ToolCallEvent, ToolCallPhase};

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
                format!(
                    "连续 {count} 次执行 {tool}，参数和返回结果都相同。这条提醒不会停止任务。可以让助手换个方法。"
                )
            }
            Self::ErrorLoop { tool, count } => {
                format!("工具 {tool} 连续失败 {count} 次且错误相似，可能无法通过重试解决。")
            }
            Self::Alternation { first, second } if first == second => {
                format!("{first} 反复执行相同的两步，结果没有变化。可让助手换个方法。")
            }
            Self::Alternation { first, second } => {
                format!("{first} 和 {second} 反复执行相同的两步，结果没有变化。可让助手换个方法。")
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
    result: u64,
    failed: bool,
}

/// Some adapters only send arguments at start. Keep fingerprints, never the
/// actual file contents, while several tools may be in flight at once.
#[derive(Debug)]
struct InFlight {
    tool: String,
    args: u64,
    stream: Option<u64>,
}

fn arguments(call: &ToolCallEvent) -> Option<u64> {
    // Value hashes objects independent of key order. An absent / placeholder
    // payload is not evidence that two calls have the same target.
    call.input
        .as_ref()
        .filter(|value| match value {
            serde_json::Value::Null => false,
            serde_json::Value::Object(map) => !map.is_empty(),
            serde_json::Value::Array(list) => !list.is_empty(),
            serde_json::Value::String(text) => !text.trim().is_empty(),
            _ => true,
        })
        .map(hash_of)
}

fn hash_of<T: Hash + ?Sized>(text: &T) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Watches events and reports loops.
#[derive(Debug)]
pub struct StuckDetector {
    config: StuckConfig,
    calls: VecDeque<CallRecord>,
    pending: HashMap<String, InFlight>,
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
            pending: HashMap::new(),
            assistant_only_turns: 0,
            compactions: VecDeque::new(),
            cursor: 0,
            reported: Vec::new(),
        }
    }

    fn track_call(&mut self, call: &ToolCallEvent) {
        match call.phase {
            ToolCallPhase::Started => {
                self.pending.remove(&call.call_id);
                if let Some(args) = arguments(call)
                    && !call.call_id.is_empty()
                    && self.pending.len() < 256
                {
                    self.pending.insert(
                        call.call_id.clone(),
                        InFlight {
                            tool: call.tool.clone(),
                            args,
                            stream: None,
                        },
                    );
                }
            }
            ToolCallPhase::Updated => {
                if let Some(pending) = self.pending.get_mut(&call.call_id)
                    && let Some(chunk) = &call.output
                {
                    pending.stream = Some(hash_of(&(pending.stream, chunk)));
                }
            }
            ToolCallPhase::RequiresAction => {}
            ToolCallPhase::Finished => {
                self.assistant_only_turns = 0;
                let pending = self
                    .pending
                    .remove(&call.call_id)
                    .filter(|p| p.tool == call.tool);
                let Some(args_hash) = arguments(call).or_else(|| pending.as_ref().map(|p| p.args))
                else {
                    self.calls.clear();
                    return;
                };
                let output = call
                    .output
                    .as_ref()
                    .map(hash_of)
                    .or_else(|| pending.and_then(|p| p.stream));
                let error = call.error.as_deref().map(normalise_error);
                self.calls.push_back(CallRecord {
                    tool: call.tool.clone(),
                    args_hash,
                    result: hash_of(&(output, &error, call.exit_code)),
                    failed: error.is_some() || call.exit_code.is_some_and(|code| code != 0),
                });
                let keep = self
                    .config
                    .alternation_window
                    .max(self.config.identical_calls)
                    .max(self.config.error_loop);
                while self.calls.len() > keep {
                    self.calls.pop_front();
                }
            }
        }
    }

    /// Feed one event. Returns a pattern when it should be reported.
    ///
    /// A pattern is reported once per occurrence: the same pattern is not
    /// repeated until the stream returns to a healthy state, which is what keeps
    /// a stuck loop from producing one notice per event.
    pub fn observe(&mut self, event: &RuntimeEvent) -> Option<StuckPattern> {
        match event {
            RuntimeEvent::ToolCall { event } => self.track_call(event),
            RuntimeEvent::MessageUpdated {
                role: crate::domain::MessageRole::User,
                ..
            }
            | RuntimeEvent::Bound { .. }
            | RuntimeEvent::Stopped { .. } => {
                *self = Self::new(self.config);
                return None;
            }
            RuntimeEvent::TurnStarted { .. } => {
                self.calls.clear();
                self.pending.clear();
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
        if detected.is_none() {
            self.reported.clear();
        }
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

        let same = first.failed == matches!(tag, StuckPatternTag::Error)
            && tail.iter().all(|call| *call == *first);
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
            *call == expected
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
mod tests;
