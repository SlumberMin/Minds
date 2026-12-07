//! Turning a runtime transcript back into domain events.
//!
//! Opening an existing session starts with an empty view: the runtime only
//! streams what happens next. `get_messages` returns the transcript, and this
//! module converts it into the same `RuntimeEvent`s the UI already renders, so
//! history and live streaming share one code path.
//!
//! Kept separate from `translate.rs` because it is the inverse direction:
//! `translate` handles frames as they arrive, this one reconstructs a finished
//! conversation in one pass.

use minds_runtime::domain::{
    MessagePatch, MessageRole, MessageStatus, RuntimeEvent, ToolCallEvent, ToolCallPhase,
    UsageReport,
};

use crate::translate::{self, usage_report};

/// Convert one transcript into the events that reproduce it.
///
/// Tool results are folded into the tool call they answer rather than emitted as
/// separate messages: the UI groups them that way, and a transcript stores them
/// as pairs.
pub fn history_events(messages: &[omp_rpc::AgentMessage]) -> Vec<RuntimeEvent> {
    let mut events = Vec::new();
    // Built once: looking each call's result up by scanning the whole transcript
    // made this quadratic, and a long session is exactly where it would hurt.
    let results = tool_results_by_call(messages);
    let mut index = 0usize;

    while index < messages.len() {
        match &messages[index] {
            omp_rpc::AgentMessage::User(message) => {
                let text = user_text(message);
                if !text.trim().is_empty() {
                    events.push(RuntimeEvent::MessageUpdated {
                        message_id: format!("history-user-{index}"),
                        role: MessageRole::User,
                        patch: MessagePatch {
                            replace_text: Some(text),
                            status: Some(MessageStatus::Complete),
                            ..MessagePatch::default()
                        },
                    });
                }
                index += 1;
            }
            omp_rpc::AgentMessage::Assistant(message) => {
                let message_id = format!("history-assistant-{index}");
                let content = message.content.as_deref().unwrap_or(&[]);

                // Visible text becomes the message body; thinking is kept apart.
                let text = content
                    .iter()
                    .filter_map(|block| match block {
                        omp_rpc::AssistantContent::Text(text) => text.text.clone(),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let reasoning = content
                    .iter()
                    .filter_map(|block| match block {
                        omp_rpc::AssistantContent::Thinking(thinking) => thinking.thinking.clone(),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                if !text.is_empty() || !reasoning.is_empty() {
                    events.push(RuntimeEvent::MessageUpdated {
                        message_id: message_id.clone(),
                        role: MessageRole::Assistant,
                        patch: MessagePatch {
                            replace_text: (!text.is_empty()).then_some(text),
                            append_reasoning: (!reasoning.is_empty()).then_some(reasoning),
                            status: Some(MessageStatus::Complete),
                            ..MessagePatch::default()
                        },
                    });
                }

                // Each announced tool call, paired with the result that follows.
                for block in content {
                    let omp_rpc::AssistantContent::ToolCall(call) = block else {
                        continue;
                    };
                    let (Some(call_id), Some(tool)) = (call.id.clone(), call.name.clone()) else {
                        continue;
                    };
                    let input = call.arguments.clone().map(serde_json::Value::Object);
                    events.push(RuntimeEvent::ToolCall {
                        event: ToolCallEvent {
                            call_id: call_id.clone(),
                            phase: ToolCallPhase::Started,
                            tool: tool.clone(),
                            input,
                            output: None,
                            exit_code: None,
                            error: None,
                        },
                    });

                    if let Some(result) = results.get(call_id.as_str()) {
                        events.push(RuntimeEvent::ToolCall {
                            event: ToolCallEvent {
                                call_id,
                                phase: ToolCallPhase::Finished,
                                tool,
                                input: None,
                                output: Some(user_content_text(&result.content)),
                                exit_code: None,
                                error: result
                                    .is_error
                                    .filter(|error| *error)
                                    .map(|_| user_content_text(&result.content)),
                            },
                        });
                    }
                }

                index += 1;
            }
            // Results were folded into their calls above.
            omp_rpc::AgentMessage::ToolResult(_) => index += 1,
            _ => index += 1,
        }
    }

    events
}

/// Index every tool result by the call it answers.
///
/// One pass instead of one scan per call. A result without a `tool_call_id`
/// cannot be matched and is skipped rather than guessed at.
fn tool_results_by_call(
    messages: &[omp_rpc::AgentMessage],
) -> std::collections::HashMap<&str, &omp_rpc::ToolResultMessage> {
    let mut results = std::collections::HashMap::new();
    for message in messages {
        if let omp_rpc::AgentMessage::ToolResult(result) = message
            && let Some(call_id) = result.tool_call_id.as_deref()
        {
            // First wins: a retried call reuses its id, and the earlier result is
            // the one the transcript recorded first.
            results.entry(call_id).or_insert(result);
        }
    }
    results
}

fn user_text(message: &omp_rpc::UserMessage) -> String {
    match &message.content {
        Some(omp_rpc::MessageContent::String(text)) => text.clone(),
        Some(omp_rpc::MessageContent::UserContentList(content)) => {
            user_content_text(&Some(content.clone()))
        }
        None => String::new(),
    }
}

/// Concatenate the text blocks of user content, ignoring images and files.
fn user_content_text(content: &Option<Vec<omp_rpc::UserContent>>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    content
        .iter()
        .filter_map(|block| match block {
            omp_rpc::UserContent::Text(text) => text.text.clone(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The session's total usage, summed from every assistant message.
pub fn history_usage(messages: &[omp_rpc::AgentMessage]) -> Option<UsageReport> {
    let mut total: Option<UsageReport> = None;
    for message in messages {
        let omp_rpc::AgentMessage::Assistant(assistant) = message else {
            continue;
        };
        let Some(report) = usage_report(assistant.usage.as_ref()) else {
            continue;
        };
        total = Some(match total {
            None => report,
            Some(previous) => UsageReport {
                input_tokens: previous.input_tokens + report.input_tokens,
                output_tokens: previous.output_tokens + report.output_tokens,
                cache_read_tokens: previous.cache_read_tokens + report.cache_read_tokens,
                cache_write_tokens: previous.cache_write_tokens + report.cache_write_tokens,
                total_tokens: previous.total_tokens + report.total_tokens,
                cost: minds_runtime::domain::UsageCost {
                    input: previous.cost.input + report.cost.input,
                    output: previous.cost.output + report.cost.output,
                    cache_read: previous.cost.cache_read + report.cost.cache_read,
                    cache_write: previous.cost.cache_write + report.cost.cache_write,
                    total: previous.cost.total + report.cost.total,
                },
            },
        });
    }
    total
}

/// Read the whole transcript and convert it. Exposed for the adapter.
pub fn read_history(client: &omp_rpc::Client) -> Result<Vec<RuntimeEvent>, String> {
    let messages = client.get_messages().map_err(|error| error.to_string())?;
    Ok(history_events(&messages))
}

/// Usage of a whole transcript, for the sidebar totals on open.
pub fn read_history_usage(client: &omp_rpc::Client) -> Result<Option<UsageReport>, String> {
    let messages = client.get_messages().map_err(|error| error.to_string())?;
    Ok(history_usage(&messages))
}

/// Re-export so callers need only this module for history work.
pub use translate::map_role as role;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decode(value: serde_json::Value) -> omp_rpc::AgentMessage {
        omp_rpc::AgentMessage::from_value(value).expect("message decodes")
    }

    fn user(text: &str) -> omp_rpc::AgentMessage {
        decode(json!({ "role": "user", "content": [{ "type": "text", "text": text }] }))
    }

    fn assistant_text(text: &str) -> omp_rpc::AgentMessage {
        decode(json!({ "role": "assistant", "content": [{ "type": "text", "text": text }] }))
    }

    #[test]
    fn a_transcript_becomes_user_and_assistant_messages() {
        let events = history_events(&[user("hello"), assistant_text("hi there")]);
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            RuntimeEvent::MessageUpdated { role: MessageRole::User, patch, .. }
                if patch.replace_text.as_deref() == Some("hello")
        ));
        assert!(matches!(
            &events[1],
            RuntimeEvent::MessageUpdated { role: MessageRole::Assistant, patch, .. }
                if patch.replace_text.as_deref() == Some("hi there")
        ));
    }

    #[test]
    fn a_tool_call_is_paired_with_its_result() {
        let messages = vec![
            user("write a file"),
            decode(json!({
                "role": "assistant",
                "content": [{ "type": "toolCall", "id": "call-1", "name": "write", "arguments": { "path": "a.txt" } }]
            })),
            decode(json!({
                "role": "toolResult",
                "toolCallId": "call-1",
                "toolName": "write",
                "content": [{ "type": "text", "text": "written" }]
            })),
        ];
        let events = history_events(&messages);
        let calls: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RuntimeEvent::ToolCall { event } => Some(event.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(calls.len(), 2, "start and finish, not a separate message");
        assert_eq!(calls[0].phase, ToolCallPhase::Started);
        assert_eq!(calls[1].phase, ToolCallPhase::Finished);
        assert_eq!(calls[1].output.as_deref(), Some("written"));
    }

    #[test]
    fn a_failed_tool_result_is_marked_as_an_error() {
        let messages = vec![
            decode(json!({
                "role": "assistant",
                "content": [{ "type": "toolCall", "id": "c1", "name": "shell", "arguments": {} }]
            })),
            decode(json!({
                "role": "toolResult", "toolCallId": "c1", "toolName": "shell",
                "isError": true, "content": [{ "type": "text", "text": "boom" }]
            })),
        ];
        let events = history_events(&messages);
        let finished = events
            .iter()
            .filter_map(|event| match event {
                RuntimeEvent::ToolCall { event } if event.phase == ToolCallPhase::Finished => {
                    Some(event)
                }
                _ => None,
            })
            .next()
            .expect("a finished call");
        assert!(finished.error.is_some());
    }

    #[test]
    fn thinking_is_kept_separate_from_visible_text() {
        let message = decode(json!({
            "role": "assistant",
            "content": [
                { "type": "thinking", "thinking": "let me think" },
                { "type": "text", "text": "answer" }
            ]
        }));
        let events = history_events(&[message]);
        let RuntimeEvent::MessageUpdated { patch, .. } = &events[0] else {
            panic!("expected a message");
        };
        assert_eq!(patch.replace_text.as_deref(), Some("answer"));
        assert_eq!(patch.append_reasoning.as_deref(), Some("let me think"));
    }

    #[test]
    fn an_empty_user_message_is_skipped() {
        let events = history_events(&[user("   ")]);
        assert!(events.is_empty());
    }

    #[test]
    fn a_string_content_message_is_understood() {
        let message = decode(json!({ "role": "user", "content": "plain string" }));
        let events = history_events(&[message]);
        assert!(matches!(
            &events[0],
            RuntimeEvent::MessageUpdated { patch, .. }
                if patch.replace_text.as_deref() == Some("plain string")
        ));
    }

    #[test]
    fn usage_is_summed_across_assistant_messages() {
        let first = decode(json!({
            "role": "assistant",
            "content": [{ "type": "text", "text": "a" }],
            "usage": { "input": 100, "output": 10, "totalTokens": 110, "cost": { "input": 0.01, "output": 0.001, "total": 0.011 } }
        }));
        let second = decode(json!({
            "role": "assistant",
            "content": [{ "type": "text", "text": "b" }],
            "usage": { "input": 200, "output": 20, "totalTokens": 220, "cost": { "input": 0.02, "output": 0.002, "total": 0.022 } }
        }));
        let total = history_usage(&[first, second]).expect("usage");
        assert_eq!(total.input_tokens, 300);
        assert_eq!(total.total_tokens, 330);
        assert!((total.cost.total - 0.033).abs() < 1e-9);
    }

    #[test]
    fn a_transcript_without_usage_has_none() {
        assert!(history_usage(&[user("hi"), assistant_text("hello")]).is_none());
    }
}
