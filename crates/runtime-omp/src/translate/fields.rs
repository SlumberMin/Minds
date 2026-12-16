//! Stateless mappings shared by streaming and history replay.
use minds_runtime::domain::{MessageRole, NoticeLevel, TurnStatus, UsageCost, UsageReport};
use serde_json::Value;

/// Extract displayable text and an exit code from a tool result, tolerating
/// every shape OMP uses. Unknown shapes are stringified rather than dropped, so
/// the user can still see what the tool returned.
pub(crate) fn summarise_tool_result(result: Option<&Value>) -> (Option<String>, Option<i32>) {
    let Some(result) = result else {
        return (None, None);
    };
    match result {
        Value::String(text) => (Some(text.clone()), None),
        Value::Object(map) => {
            let exit_code = [Some(result), map.get("details")]
                .into_iter()
                .flatten()
                .find_map(|value| {
                    value
                        .get("exitCode")
                        .or_else(|| value.get("exit_code"))
                        .and_then(Value::as_i64)
                        .and_then(|n| i32::try_from(n).ok())
                });
            let text = ["output", "stdout", "content", "text", "stderr", "error"]
                .into_iter()
                .find_map(|key| tool_text(map.get(key)))
                .or_else(|| {
                    (!map.is_empty())
                        .then(|| serde_json::to_string_pretty(result).ok())
                        .flatten()
                });
            (text, exit_code)
        }
        Value::Null => (None, None),
        other => (Some(other.to_string()), None),
    }
}

fn tool_text(value: Option<&Value>) -> Option<String> {
    let text = match value? {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) => map.get("message")?.as_str()?.to_owned(),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// Prefer explicit error fields to progress output. Only text blocks may
/// become diagnostics, never the JSON envelope or embedded tool arguments.
pub(crate) fn tool_failure(result: Option<&Value>, exit: Option<i32>) -> String {
    let text = result.and_then(|value| {
        let details = value.get("details");
        [
            "stderr",
            "error",
            "errorMessage",
            "message",
            "content",
            "output",
            "stdout",
        ]
        .into_iter()
        .find_map(|key| tool_text(value.get(key)).or_else(|| tool_text(details?.get(key))))
        .or_else(|| tool_text(Some(value)))
    });
    let line = text.as_deref().and_then(|text| {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let first = lines.next()?;
        Some(
            lines
                .rev()
                .find(|l| {
                    let lower = l.to_ascii_lowercase();
                    [
                        "error",
                        "denied",
                        "not found",
                        "no such",
                        "failed",
                        "拒绝",
                        "找不到",
                        "失败",
                    ]
                    .iter()
                    .any(|keyword| lower.contains(keyword))
                })
                .unwrap_or(first),
        )
    });
    let detail: String = line
        .unwrap_or("工具未返回错误详情")
        .chars()
        .take(240)
        .collect();
    match exit {
        Some(code) => format!("{detail}（退出码 {code}）"),
        None => detail,
    }
}

/// Convert the wire's optional counters into a report, or `None` when the
/// runtime measured nothing (a failed turn may carry no usage at all).
pub fn usage_report(usage: Option<&omp_rpc::Usage>) -> Option<UsageReport> {
    let usage = usage?;
    let zero_if_absent = |value: Option<i64>| value.unwrap_or(0);
    let input = zero_if_absent(usage.input);
    let output = zero_if_absent(usage.output);
    let cache_read = zero_if_absent(usage.cache_read);
    let cache_write = zero_if_absent(usage.cache_write);

    // A usage frame with no counters carries no information; reporting zeros
    // would look like a free turn.
    if input == 0
        && output == 0
        && cache_read == 0
        && cache_write == 0
        && usage.total_tokens.unwrap_or(0) == 0
    {
        return None;
    }

    let cost = usage.cost.as_ref();
    let money = |value: Option<f64>| value.unwrap_or(0.0);
    Some(UsageReport {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: usage.cache_read,
        cache_write_tokens: cache_write,
        total_tokens: usage.total_tokens.unwrap_or_else(|| {
            input
                .saturating_add(output)
                .saturating_add(cache_read)
                .saturating_add(cache_write)
        }),
        cost: UsageCost {
            input: money(cost.and_then(|cost| cost.input)),
            output: money(cost.and_then(|cost| cost.output)),
            cache_read: money(cost.and_then(|cost| cost.cache_read)),
            cache_write: money(cost.and_then(|cost| cost.cache_write)),
            total: money(cost.and_then(|cost| cost.total)),
        },
    })
}

/// Map the typed `prompt_result` status onto a domain turn status.
///
/// The wire enum is closed, so there is nothing to guess: `Error` is the only
/// failure case and maps to `Failed` rather than being reported as success.
pub fn map_prompt_status(status: omp_rpc::PromptStatus) -> TurnStatus {
    match status {
        omp_rpc::PromptStatus::Completed => TurnStatus::Completed,
        omp_rpc::PromptStatus::Aborted => TurnStatus::Aborted,
        omp_rpc::PromptStatus::Error => TurnStatus::Failed,
    }
}

/// Map the typed notice level onto a domain level.
pub fn map_notify_type(level: omp_rpc::NotifyType) -> NoticeLevel {
    match level {
        omp_rpc::NotifyType::Error => NoticeLevel::Error,
        omp_rpc::NotifyType::Warning => NoticeLevel::Warning,
        _ => NoticeLevel::Info,
    }
}

/// Roles the domain model knows. Anything else is reported as `system` so an
/// unfamiliar role still reaches the transcript instead of disappearing.
pub fn map_role(role: Option<&str>) -> MessageRole {
    match role {
        Some("assistant") => MessageRole::Assistant,
        Some("user") => MessageRole::User,
        _ => MessageRole::System,
    }
}

pub(crate) fn add_usage(left: UsageReport, right: UsageReport) -> UsageReport {
    UsageReport {
        input_tokens: left.input_tokens.saturating_add(right.input_tokens),
        output_tokens: left.output_tokens.saturating_add(right.output_tokens),
        cache_read_tokens: left
            .cache_read_tokens
            .zip(right.cache_read_tokens)
            .map(|(a, b)| a.saturating_add(b)),
        cache_write_tokens: left
            .cache_write_tokens
            .saturating_add(right.cache_write_tokens),
        total_tokens: left.total_tokens.saturating_add(right.total_tokens),
        cost: UsageCost {
            input: left.cost.input + right.cost.input,
            output: left.cost.output + right.cost.output,
            cache_read: left.cost.cache_read + right.cost.cache_read,
            cache_write: left.cost.cache_write + right.cost.cache_write,
            total: left.cost.total + right.cost.total,
        },
    }
}
