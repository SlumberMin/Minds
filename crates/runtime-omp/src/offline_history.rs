//! Reading a session's transcript straight off disk.
//!
//! The runtime's own history arrives only after a process has spawned and
//! answered `get_messages` — about 1.3 s on this machine. A session file holds
//! the same messages already, in the same order, so switching sessions can show
//! the conversation immediately and let the runtime attach in the background.
//!
//! Only `type: "message"` records are read, including the tool calls an
//! assistant message announces and the `toolResult` messages that answer them.
//! Model changes and activation records are skipped: they carry run state.

use std::io::{BufRead, BufReader};
use std::path::Path;

use minds_runtime::domain::{
    MessagePatch, MessageRole, MessageStatus, RuntimeEvent, ToolCallEvent, ToolCallPhase,
    UsageReport,
};

use crate::translate::usage_report;

/// A transcript read from a session file, ready to render.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OfflineHistory {
    pub events: Vec<RuntimeEvent>,
    /// Sum of every assistant message's usage, when the file recorded any.
    pub usage: Option<UsageReport>,
    pub malformed_lines: usize,
}

/// Read `path` as a transcript.
///
/// Errors are returned only for a file that cannot be opened; individual
/// unparseable lines are counted, because a session being written by a live
/// runtime ends mid-line and that must not fail the whole read.
pub fn read_session_file(path: &Path) -> std::io::Result<OfflineHistory> {
    let file = std::fs::File::open(path)?;
    Ok(read_lines(BufReader::new(file).lines()))
}

fn read_lines(lines: impl Iterator<Item = std::io::Result<String>>) -> OfflineHistory {
    let mut history = OfflineHistory::default();
    let mut index = 0usize;

    for line in lines {
        let Ok(line) = line else {
            // A tail still being written is not corruption; keep what we have.
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            history.malformed_lines += 1;
            continue;
        };
        if value.get("type").and_then(serde_json::Value::as_str) != Some("message") {
            continue;
        }
        let Some(message) = value.get("message") else {
            continue;
        };
        // A tool result closes the call it answers, the same pairing the
        // live history uses, so tool rows survive a repaint from disk.
        if let Some(event) = tool_result_event(message) {
            history.events.push(event);
            continue;
        }
        let Some(role) = role_of(message) else {
            continue;
        };

        if let Some(patch) = patches(message) {
            history.events.push(RuntimeEvent::MessageUpdated {
                message_id: format!("file-{index}"),
                role,
                patch,
            });
            index += 1;
        }
        if role == MessageRole::Assistant {
            history.events.extend(tool_call_events(message));
        }
        if role == MessageRole::Assistant
            && let Some(usage) = message.get("usage").and_then(usage_of)
        {
            history.usage = Some(match history.usage {
                Some(total) => add_usage(total, usage),
                None => usage,
            });
        }
    }

    history
}

fn role_of(message: &serde_json::Value) -> Option<MessageRole> {
    match message.get("role").and_then(serde_json::Value::as_str)? {
        "user" => Some(MessageRole::User),
        "assistant" => Some(MessageRole::Assistant),
        "system" => Some(MessageRole::System),
        // Tool results are part of a tool call, which this reader does not
        // reconstruct; showing them as messages would be wrong.
        _ => None,
    }
}

/// Every `toolCall` block of an assistant message, as a started call.
fn tool_call_events(message: &serde_json::Value) -> Vec<RuntimeEvent> {
    let Some(content) = message.get("content").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    content
        .iter()
        .filter(|block| block.get("type").and_then(serde_json::Value::as_str) == Some("toolCall"))
        .filter_map(|block| {
            let call_id = block.get("id")?.as_str()?.to_string();
            let tool = block.get("name")?.as_str()?.to_string();
            Some(RuntimeEvent::ToolCall {
                event: ToolCallEvent {
                    call_id,
                    phase: ToolCallPhase::Started,
                    tool,
                    input: block.get("arguments").cloned(),
                    output: None,
                    exit_code: None,
                    error: None,
                },
            })
        })
        .collect()
}

/// A `toolResult` message as the finish of its call.
fn tool_result_event(message: &serde_json::Value) -> Option<RuntimeEvent> {
    if message.get("role").and_then(serde_json::Value::as_str) != Some("toolResult") {
        return None;
    }
    let call_id = message.get("toolCallId")?.as_str()?.to_string();
    let tool = message
        .get("toolName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let output = message
        .get("content")
        .and_then(serde_json::Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(serde_json::Value::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let failed = message.get("isError").and_then(serde_json::Value::as_bool) == Some(true);
    Some(RuntimeEvent::ToolCall {
        event: ToolCallEvent {
            call_id,
            phase: ToolCallPhase::Finished,
            tool,
            input: None,
            error: failed.then(|| output.clone()),
            output: Some(output),
            exit_code: None,
        },
    })
}

/// One patch carrying the whole message body.
///
/// The file stores a finished message, so this is a replacement rather than an
/// append: the reader never streams.
fn patches(message: &serde_json::Value) -> Option<MessagePatch> {
    // String-form content (plain user text) is as valid as block arrays;
    // only-array acceptance silently dropped those messages on replay.
    if let Some(text) = message.get("content").and_then(serde_json::Value::as_str) {
        if text.trim().is_empty() {
            return None;
        }
        return Some(MessagePatch {
            replace_text: Some(text.to_owned()),
            status: Some(MessageStatus::Complete),
            ..MessagePatch::default()
        });
    }
    let content = message.get("content")?.as_array()?;
    let mut text = String::new();
    let mut reasoning = String::new();
    for block in content {
        match block.get("type").and_then(serde_json::Value::as_str) {
            Some("text") => {
                if let Some(chunk) = block.get("text").and_then(serde_json::Value::as_str) {
                    text.push_str(chunk);
                }
            }
            Some("thinking") => {
                if let Some(chunk) = block.get("thinking").and_then(serde_json::Value::as_str) {
                    reasoning.push_str(chunk);
                }
            }
            _ => {}
        }
    }
    if text.trim().is_empty() && reasoning.trim().is_empty() {
        return None;
    }
    Some(MessagePatch {
        replace_text: Some(text),
        append_reasoning: (!reasoning.is_empty()).then_some(reasoning),
        status: Some(MessageStatus::Complete),
        ..MessagePatch::default()
    })
}

/// Decode the `usage` object a session file records on an assistant message.
///
/// Shape mirrors the wire's usage; `usage_report` normalises it into the domain
/// report so file history and live turns produce identical totals.
fn usage_of(value: &serde_json::Value) -> Option<UsageReport> {
    let wire: omp_rpc::Usage = serde_json::from_value(value.clone()).ok()?;
    usage_report(Some(&wire))
}

fn add_usage(left: UsageReport, right: UsageReport) -> UsageReport {
    UsageReport {
        input_tokens: left.input_tokens + right.input_tokens,
        output_tokens: left.output_tokens + right.output_tokens,
        cache_read_tokens: left.cache_read_tokens + right.cache_read_tokens,
        cache_write_tokens: left.cache_write_tokens + right.cache_write_tokens,
        total_tokens: left.total_tokens + right.total_tokens,
        cost: minds_runtime::domain::UsageCost {
            input: left.cost.input + right.cost.input,
            output: left.cost.output + right.cost.output,
            cache_read: left.cost.cache_read + right.cost.cache_read,
            cache_write: left.cost.cache_write + right.cost.cache_write,
            total: left.cost.total + right.cost.total,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(entries: &[&str]) -> OfflineHistory {
        read_lines(entries.iter().map(|line| Ok((*line).to_string())))
    }

    const USER: &str = r#"{"type":"message","message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#;
    const ASSISTANT: &str = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"hi there"}]}}"#;

    #[test]
    fn reads_a_user_and_an_assistant_message_in_order() {
        let history = lines(&[USER, ASSISTANT]);
        assert_eq!(history.events.len(), 2);
        match &history.events[0] {
            RuntimeEvent::MessageUpdated { role, patch, .. } => {
                assert_eq!(role, &MessageRole::User);
                assert_eq!(patch.replace_text.as_deref(), Some("hello"));
            }
            other => panic!("expected a message, got {other:?}"),
        }
        match &history.events[1] {
            RuntimeEvent::MessageUpdated { role, patch, .. } => {
                assert_eq!(role, &MessageRole::Assistant);
                assert_eq!(patch.replace_text.as_deref(), Some("hi there"));
            }
            other => panic!("expected a message, got {other:?}"),
        }
    }

    #[test]
    fn non_message_records_are_skipped() {
        let header = r#"{"type":"session","id":"s","timestamp":"t","cwd":"/x"}"#;
        let model = r#"{"type":"model_change","model":"m"}"#;
        let history = lines(&[header, model, USER]);
        assert_eq!(history.events.len(), 1);
    }

    #[test]
    fn tool_calls_are_paired_with_their_results() {
        let call = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"ls"}}]}}"#;
        let result = r#"{"type":"message","message":{"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[{"type":"text","text":"out"}]}}"#;
        let events = lines(&[call, result]).events;
        assert_eq!(events.len(), 2, "start and finish, no message");
        match &events[1] {
            RuntimeEvent::ToolCall { event } => {
                assert_eq!(event.phase, ToolCallPhase::Finished);
                assert_eq!(event.output.as_deref(), Some("out"));
            }
            other => panic!("expected a tool call, got {other:?}"),
        }
    }

    #[test]
    fn thinking_is_kept_separate_from_text() {
        let entry = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"thinking","thinking":"hmm"},{"type":"text","text":"answer"}]}}"#;
        let history = lines(&[entry]);
        match &history.events[0] {
            RuntimeEvent::MessageUpdated { patch, .. } => {
                assert_eq!(patch.replace_text.as_deref(), Some("answer"));
                assert_eq!(patch.append_reasoning.as_deref(), Some("hmm"));
            }
            other => panic!("expected a message, got {other:?}"),
        }
    }

    #[test]
    fn a_malformed_line_is_counted_and_skipped() {
        let history = lines(&[USER, "{ not json", ASSISTANT]);
        assert_eq!(history.events.len(), 2);
        assert_eq!(history.malformed_lines, 1);
    }

    #[test]
    fn usage_is_summed_across_assistant_messages() {
        let first = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"a"}],"usage":{"input":10,"output":2,"cacheRead":0,"cacheWrite":0,"totalTokens":12,"cost":{"input":0.1,"output":0.2,"cacheRead":0.0,"cacheWrite":0.0,"total":0.3}}}}"#;
        let second = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"b"}],"usage":{"input":5,"output":1,"cacheRead":0,"cacheWrite":0,"totalTokens":6,"cost":{"input":0.05,"output":0.1,"cacheRead":0.0,"cacheWrite":0.0,"total":0.15}}}}"#;
        let usage = lines(&[first, second]).usage.expect("usage summed");
        assert_eq!(usage.input_tokens, 15);
        assert_eq!(usage.output_tokens, 3);
        assert!((usage.cost.total - 0.45).abs() < 1e-9);
    }
}
