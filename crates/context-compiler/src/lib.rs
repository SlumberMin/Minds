//! Context compiler (architecture §5.1 L5). Takes candidate layers in
//! priority order and emits a context that never exceeds the budget
//! (acceptance §4.13: overrun rate 0), plus a per-layer token ledger.
//! Every injected layer carries a source tag (OWASP LLM01 mitigation).

pub mod budget;
pub mod cache;
pub mod compress;

use serde::Serialize;

/// Approximate token count (chars/4, rounded up). Conservative for code.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// One candidate layer, e.g. `repo-map` or `memory`.
#[derive(Debug, Clone)]
pub struct Layer {
    pub name: String,
    /// Items in priority order; whole items are kept or dropped.
    pub items: Vec<String>,
    /// Optional cap for this layer within the overall budget.
    pub max_tokens: Option<usize>,
    /// Budget module this layer draws from (see [`budget::ModuleBudget`]).
    /// When set, `compile` intersects the layer cap with the module grant
    /// from [`compile_with_modules`]; `None` keeps the legacy behaviour.
    pub module: Option<String>,
}

impl Layer {
    /// A layer bound to a budget module name (no hard cap of its own).
    pub fn in_module(
        name: impl Into<String>,
        module: impl Into<String>,
        items: Vec<String>,
    ) -> Self {
        Self {
            name: name.into(),
            items,
            max_tokens: None,
            module: Some(module.into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompileRequest {
    pub layers: Vec<Layer>,
    pub budget: usize,
    /// Module budget policy. `None` uses the per-layer caps as written.
    pub modules: Option<Vec<budget::ModuleBudget>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub name: String,
    pub tokens: usize,
    pub kept: usize,
    pub dropped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextLedger {
    pub layers: Vec<LedgerEntry>,
    pub budget: usize,
    pub used: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledContext {
    pub text: String,
    pub ledger: ContextLedger,
}

fn open_tag(name: &str) -> String {
    format!("<minds-context source=\"{name}\" trust=\"data\">\n")
}
const CLOSE_TAG: &str = "</minds-context>\n";

/// Compile layers greedily in order; an item that would overflow the
/// layer cap or the remaining budget is dropped (never truncated mid-item).
///
/// When `req.modules` is set, each layer's cap is intersected with its
/// module's grant from [`budget::allocate`]; layers without a module keep
/// their own cap. The total budget still bounds everything.
pub fn compile(req: &CompileRequest) -> CompiledContext {
    let grants = req.modules.as_ref().map(|modules| {
        let amounts = budget::allocate(req.budget, modules);
        modules
            .iter()
            .map(|m| m.name.clone())
            .zip(amounts)
            .collect::<std::collections::HashMap<_, _>>()
    });
    let mut text = String::new();
    let mut used = 0usize;
    let mut ledger = Vec::new();
    for layer in &req.layers {
        let wrapper = estimate_tokens(&open_tag(&layer.name)) + estimate_tokens(CLOSE_TAG);
        let mut body = String::new();
        let mut layer_tokens = 0usize;
        let mut kept = 0usize;
        for item in &layer.items {
            let cost = estimate_tokens(item) + 1;
            let projected = layer_tokens + cost;
            let module_cap = layer
                .module
                .as_ref()
                .and_then(|name| grants.as_ref().and_then(|map| map.get(name).copied()));
            let layer_cap = match (layer.max_tokens, module_cap) {
                (Some(cap), Some(grant)) => Some(cap.min(grant)),
                (Some(cap), None) => Some(cap),
                (None, Some(grant)) => Some(grant),
                (None, None) => None,
            };
            let within_layer = layer_cap.is_none_or(|cap| projected + wrapper <= cap);
            let within_budget = used + projected + wrapper <= req.budget;
            if within_layer && within_budget {
                body.push_str(item.trim_end());
                body.push('\n');
                layer_tokens = projected;
                kept += 1;
            }
        }
        let tokens = if kept > 0 {
            text.push_str(&open_tag(&layer.name));
            text.push_str(&body);
            text.push_str(CLOSE_TAG);
            layer_tokens + wrapper
        } else {
            0
        };
        used += tokens;
        ledger.push(LedgerEntry {
            name: layer.name.clone(),
            tokens,
            kept,
            dropped: layer.items.len() - kept,
        });
    }
    CompiledContext {
        text,
        ledger: ContextLedger {
            layers: ledger,
            budget: req.budget,
            used,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, items: &[&str], cap: Option<usize>) -> Layer {
        Layer {
            name: name.into(),
            items: items.iter().map(|s| s.to_string()).collect(),
            max_tokens: cap,
            module: None,
        }
    }

    #[test]
    fn never_exceeds_budget() {
        for budget in [0, 5, 20, 37, 64, 100, 500] {
            let big = "x".repeat(120);
            let req = CompileRequest {
                layers: vec![
                    layer("repo-map", &[&big, "fn a()", &big], Some(60)),
                    layer("memory", &["use jobs=1", &big, "bun run check"], None),
                ],
                budget,
                modules: None,
            };
            let out = compile(&req);
            assert!(
                out.ledger.used <= budget,
                "budget {budget} used {}",
                out.ledger.used
            );
            assert!(
                estimate_tokens(&out.text) <= budget + 2,
                "text estimate within budget"
            );
        }
    }

    #[test]
    fn ledger_counts_and_tags() {
        let req = CompileRequest {
            layers: vec![
                layer("memory", &["a", "b"], None),
                layer("empty", &[], None),
            ],
            budget: 1000,
            modules: None,
        };
        let out = compile(&req);
        assert!(out.text.contains("source=\"memory\""));
        assert!(!out.text.contains("source=\"empty\""));
        assert_eq!(out.ledger.layers[0].kept, 2);
        assert_eq!(out.ledger.layers[1].tokens, 0);
    }

    #[test]
    fn module_grant_caps_its_layer() {
        let modules = vec![
            budget::ModuleBudget::new("repo-map", 90).with_ceiling(30),
            budget::ModuleBudget::new("memory:project", 10),
        ];
        let big = "x".repeat(120);
        let mut repo = layer("repo-map", &[&big, "fn a()"], None);
        repo.module = Some("repo-map".into());
        let mut memory = layer("memory", &["use jobs=1"], None);
        memory.module = Some("memory:project".into());
        let out = compile(&CompileRequest {
            layers: vec![repo, memory],
            budget: 1000,
            modules: Some(modules),
        });
        assert!(out.ledger.used <= 1000);
        // The 30-token ceiling keeps the big repo-map item out; the short
        // line still fits.
        assert_eq!(out.ledger.layers[0].dropped, 1);
        assert_eq!(out.ledger.layers[0].kept, 1);
        assert!(out.text.contains("fn a()"));
        assert_eq!(out.ledger.layers[1].kept, 1);
    }

    #[test]
    fn layer_cap_is_respected() {
        let req = CompileRequest {
            layers: vec![layer("repo-map", &[&"y".repeat(200)], Some(20))],
            budget: 1000,
            modules: None,
        };
        let out = compile(&req);
        assert_eq!(out.ledger.layers[0].dropped, 1);
        assert!(out.text.is_empty());
    }
}
