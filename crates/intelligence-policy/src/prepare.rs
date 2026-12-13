use super::{PolicyBundle, PolicyResolver, TaskKind};
use minds_context_compiler::estimate_tokens;
use minds_runtime::prompt::wrap;

/// Cap only host-added per-turn text, never the user input or attachments.
/// Token counts are estimates, not provider metering.
pub const ADDED_BUDGET: usize = 800;
const HEADER_ALLOWANCE: usize = 12;

pub fn is_passthrough(raw: &str) -> bool {
    raw.trim().is_empty() || raw.trim_start().starts_with('/')
}

pub struct Prepared {
    pub text: String,
    pub used: usize,
    pub included_context: bool,
    pub included_hints: bool,
}

impl PolicyBundle {
    fn guidance(&self) -> String {
        let task = &self.contract;
        if task.kind == TaskKind::General && task.constraints.is_empty() {
            // The stable rules already cover small talk.
            return String::new();
        }
        let mut out = format!("[{}] {}", task.kind.as_str(), self.task_layer);
        if !task.constraints.is_empty() {
            out.push_str(&format!("\n{}", task.constraints.join("；")));
        }
        if !task.acceptance.is_empty() {
            out.push_str(&format!("\n核验：{}", task.acceptance.join(", ")));
        }
        if task.budget.tool_calls > 0 || task.budget.minutes > 0 {
            out.push_str("\n预算：");
            if task.budget.tool_calls > 0 {
                out.push_str(&format!("工具{}次 ", task.budget.tool_calls));
            }
            if task.budget.minutes > 0 {
                out.push_str(&format!("{}分钟", task.budget.minutes));
            }
        }
        out
    }

    fn with_hints(&self, hints: &str) -> (String, bool) {
        let mut prefix = String::new();
        if !append(&mut prefix, &self.guidance()) && self.contract.kind != TaskKind::General {
            let builtin = PolicyResolver::embedded().resolve("", Some(self.contract.kind));
            append(&mut prefix, &builtin.guidance());
        }
        let included = append(&mut prefix, hints);
        (prefix, included)
    }

    pub fn context_budget(&self, hints: &str) -> usize {
        let (mut prefix, _) = self.with_hints(hints);
        if !prefix.is_empty() {
            prefix.push('\n');
        }
        ADDED_BUDGET.saturating_sub(HEADER_ALLOWANCE + estimate_tokens(&prefix))
    }

    pub fn assemble(&self, raw: &str, hints: &str, context: &str) -> Prepared {
        if is_passthrough(raw) {
            return unmodified(raw);
        }
        let (mut guidance, included_hints) = self.with_hints(hints);
        let included_context = append(&mut guidance, context);
        let text = wrap(&guidance, raw);
        let used = estimate_tokens(&text[..text.len() - raw.len()]);
        if used > ADDED_BUDGET {
            return unmodified(raw);
        }
        Prepared {
            text,
            used,
            included_context,
            included_hints,
        }
    }
}

fn unmodified(raw: &str) -> Prepared {
    Prepared {
        text: raw.into(),
        used: 0,
        included_context: false,
        included_hints: false,
    }
}

// Admit whole sections. Count the actual separators and the rounded total.
fn append(prefix: &mut String, part: &str) -> bool {
    if part.is_empty() || part.len() > ADDED_BUDGET * 4 {
        return false;
    }
    let previous = prefix.len();
    if previous != 0 {
        prefix.push('\n');
    }
    prefix.push_str(part);
    if estimate_tokens(prefix) + HEADER_ALLOWANCE > ADDED_BUDGET {
        prefix.truncate(previous);
        return false;
    }
    true
}

impl PolicyResolver {
    pub fn prepare(
        &self,
        raw: &str,
        hints: &str,
        context: &str,
        explicit: Option<TaskKind>,
    ) -> String {
        self.resolve(raw, explicit)
            .assemble(raw, hints, context)
            .text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_delta_does_not_repeat_goal_or_carry_implementation_claims() {
        let resolver = PolicyResolver::embedded();
        let raw = "审查此 diff，不改代码";
        let out = resolver.prepare(raw, "搜索失败时切换", "记忆：实现", None);
        assert!(out.contains(include_str!("../policies/review.md").trim()));
        assert!(!out.contains("FileChanged") && !out.contains("TestsPass"));
        assert_eq!(out.matches(raw).count(), 1);
        assert_eq!(minds_runtime::prompt::original(&out), raw);
    }
    #[test]
    fn whole_sections_fit_the_mixed_language_budget() {
        let bundle = PolicyResolver::embedded().resolve("实现组件", None);
        let hints = "工具A";
        let available = bundle.context_budget(hints);
        let raw = "实现组件".repeat(2100);
        let exact = bundle.assemble(&raw, hints, &"文".repeat(available));
        assert!(exact.included_context && exact.included_hints);
        assert_eq!(minds_runtime::prompt::original(&exact.text), raw);
        assert_eq!(
            exact.used,
            estimate_tokens(&exact.text[..exact.text.len() - raw.len()])
        );
        assert!(exact.used <= ADDED_BUDGET);
        let over = bundle.assemble(&raw, hints, &"文".repeat(available + 1));
        assert!(!over.included_context);
        let huge = "超".repeat(900);
        assert_eq!(bundle.context_budget(&huge), bundle.context_budget(""));
        let kept = bundle.assemble(&raw, &huge, "有效资料");
        assert!(kept.included_context && !kept.included_hints);
    }
    #[test]
    fn budget_and_passthrough() {
        let resolver = PolicyResolver::embedded();
        for raw in ["  /compact extra", "/skill:test", "", " "] {
            assert_eq!(resolver.prepare(raw, "a", "b", None), raw);
        }
        let raw = format!("审查{}", "一".repeat(5000));
        let result = resolver
            .resolve(&raw, None)
            .assemble(&raw, "ok", &"x".repeat(6000));
        assert!(result.text.ends_with(&raw));
        assert!(result.included_hints && !result.included_context);
        assert!(result.used <= ADDED_BUDGET);
    }
}
