//! Context compiler (architecture §5.1 L5). Takes candidate layers in
//! priority order and emits a context that never exceeds the budget
//! (acceptance §4.13: overrun rate 0), plus a per-layer token ledger.
//! Every injected layer carries a source tag (OWASP LLM01 mitigation).

pub mod budget;
pub mod cache;
pub mod compress;

use serde::Serialize;

/// Local budget estimate. Four ASCII characters (including whitespace)
/// cost one token. Each other Unicode scalar costs one token. Round up
/// once for the complete text.
pub fn estimate_tokens(text: &str) -> usize {
    tokens(units(text))
}

// Keep quarter-token units until a budget comparison or ledger entry.
// This makes estimating concatenation additive, even across line breaks.
const UNITS_PER_TOKEN: usize = 4;

fn units(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    text.chars()
        .map(|c| if c.is_ascii() { 1 } else { UNITS_PER_TOKEN })
        .sum()
}

fn tokens(units: usize) -> usize {
    units.div_ceil(UNITS_PER_TOKEN)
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
    /// from [`budget::allocate`]. Layers sharing a module draw from one grant.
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
    /// Increase in the estimated size of the complete rendered context.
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

// A module's own text and its ledger charges can round differently when
// other modules are interleaved. Both must stay within the same grant.
struct Grant {
    limit: usize,
    used_units: usize,
    charged: usize,
}

impl Grant {
    fn allows(&self, layer_units: usize, charge: usize) -> bool {
        tokens(self.used_units + layer_units) <= self.limit && self.charged + charge <= self.limit
    }
}

/// Compile layers greedily in order; an item that would overflow the
/// layer cap or the remaining budget is dropped (never truncated mid-item).
///
/// When `req.modules` is set, each layer's cap is intersected with its
/// module's grant from [`budget::allocate`]; layers without a module keep
/// their own cap. The total budget still bounds everything.
pub fn compile(req: &CompileRequest) -> CompiledContext {
    let mut grants = req.modules.as_ref().map(|modules| {
        let amounts = budget::allocate(req.budget, modules);
        modules
            .iter()
            .map(|m| m.name.as_str())
            .zip(amounts.into_iter().map(|limit| Grant {
                limit,
                used_units: 0,
                charged: 0,
            }))
            .collect::<std::collections::HashMap<_, _>>()
    });
    let mut text = String::new();
    let mut total_units = 0usize;
    let mut ledger = Vec::with_capacity(req.layers.len());
    for layer in &req.layers {
        let grant = layer
            .module
            .as_deref()
            .and_then(|name| grants.as_mut()?.get_mut(name));
        let before = tokens(total_units);
        let open = open_tag(&layer.name);
        let mut layer_units = units(&open) + units(CLOSE_TAG);
        let mut kept = 0;
        for item in &layer.items {
            let item = item.trim_end();
            if item.is_empty() {
                continue;
            }
            // The opening and closing tags each include their newline.
            // Each retained item gets exactly one trailing newline.
            let projected = layer_units + units(item) + units("\n");
            let after = tokens(total_units + projected);
            if after > req.budget
                || layer.max_tokens.is_some_and(|cap| tokens(projected) > cap)
                || grant
                    .as_deref()
                    .is_some_and(|g| !g.allows(projected, after - before))
            {
                continue;
            }
            if kept == 0 {
                text.push_str(&open);
            }
            text.push_str(item);
            text.push('\n');
            layer_units = projected;
            kept += 1;
        }
        if kept > 0 {
            text.push_str(CLOSE_TAG);
            total_units += layer_units;
            if let Some(grant) = grant {
                grant.used_units += layer_units;
                grant.charged += tokens(total_units) - before;
            }
        }
        ledger.push(LedgerEntry {
            name: layer.name.clone(),
            tokens: tokens(total_units) - before,
            kept,
            dropped: layer.items.len() - kept,
        });
    }
    CompiledContext {
        text,
        ledger: ContextLedger {
            layers: ledger,
            budget: req.budget,
            used: tokens(total_units),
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
    fn mixed_text_rounds_ascii_once_across_unicode_scalars() {
        for (input, expected) in [
            ("", 0),
            ("abcd", 1),
            ("abcde", 2),
            ("中文", 2),
            ("ab中cd🙂", 3),
            ("汉\n字", 3),
            ("é", 1),
            ("e\u{301}", 2),
            ("👩‍💻", 3),
        ] {
            assert_eq!(estimate_tokens(input), expected, "{input:?}");
            assert_eq!(budget::cost_of(input), expected);
            assert_eq!(compress::HistoryEntry::new("id", input).tokens(), expected);
        }
    }

    #[test]
    fn exact_fit_counts_tags_and_newlines_as_rendered() {
        let expected = format!("{}中文\nab\ncd\n{CLOSE_TAG}", open_tag("记忆"));
        let exact = estimate_tokens(&expected);
        let mut req = CompileRequest {
            layers: vec![layer("记忆", &["中文  \r\n", " \t", "ab\ncd\n"], None)],
            budget: exact,
            modules: None,
        };
        let out = compile(&req);
        assert_eq!(out.text, expected);
        assert_eq!(out.ledger.used, exact);
        assert_eq!(out.ledger.layers[0].kept, 2);
        assert_eq!(out.ledger.layers[0].dropped, 1);

        let shorter = format!("{}中文\n{CLOSE_TAG}", open_tag("记忆"));
        req.budget -= 1;
        assert_eq!(compile(&req).text, shorter);
        req.budget = exact;
        req.layers[0].max_tokens = Some(exact - 1);
        assert_eq!(compile(&req).text, shorter);
    }

    #[test]
    fn shared_grants_round_once_and_cannot_be_reused() {
        // Each layer is 15.5 tokens with tags. Together they cost 31.
        let mut req = CompileRequest {
            layers: vec![
                Layer::in_module("a", "memory", vec!["中".into()]),
                Layer::in_module("b", "memory", vec!["🙂".into()]),
            ],
            budget: 100,
            modules: None,
        };
        for cap in [16, 30, 31] {
            req.modules = Some(vec![
                budget::ModuleBudget::new("memory", 1).with_ceiling(cap),
            ]);
            let out = compile(&req);
            assert_eq!(out.ledger.used, if cap < 31 { 16 } else { 31 });
            assert_eq!(out.ledger.used, estimate_tokens(&out.text));
            assert_eq!(out.text.contains('🙂'), cap == 31);
        }
    }

    #[test]
    fn interleaved_layers_respect_both_module_and_ledger_limits() {
        // Each layer costs 15.5 in isolation. Ledger charges alternate
        // between 16 and 15, so the two memory charges would sum to 32.
        let mut req = CompileRequest {
            layers: vec![
                Layer::in_module("a", "memory", vec!["甲".into()]),
                layer("b", &["乙"], None),
                Layer::in_module("c", "memory", vec!["丙".into()]),
            ],
            budget: 100,
            modules: Some(vec![
                budget::ModuleBudget::new("memory", 1).with_ceiling(31),
            ]),
        };
        let out = compile(&req);
        assert_eq!(out.ledger.used, 31);
        assert_eq!(out.ledger.layers[2].kept, 0);
        // The inverse case: a discounted charge of 15 cannot admit 15.5.
        req.layers.remove(0);
        req.modules = Some(vec![
            budget::ModuleBudget::new("memory", 1).with_ceiling(15),
        ]);
        assert_eq!(compile(&req).ledger.layers[1].kept, 0);
    }

    #[test]
    fn a_skipped_item_never_splits_unicode_or_blocks_a_shorter_item() {
        let expected = format!("{}👩‍💻\n{CLOSE_TAG}", open_tag("a"));
        let mut req = CompileRequest {
            layers: vec![layer("a", &["太长的文字", "👩‍💻"], None)],
            budget: estimate_tokens(&expected),
            modules: None,
        };
        assert_eq!(compile(&req).text, expected);
        req.budget -= 1;
        assert!(compile(&req).text.is_empty());
    }

    #[test]
    fn never_exceeds_budget() {
        for budget in 0..=160 {
            let big = "x".repeat(120);
            let req = CompileRequest {
                layers: vec![
                    layer("repo-map", &[&big, "fn a()", &big], Some(60)),
                    layer("memory", &["使用 jobs=1", &big, "bun run check"], None),
                    layer("记忆", &["🦀 Rust", "简短\n说明"], None),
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
            assert_eq!(out.ledger.used, estimate_tokens(&out.text));
            assert_eq!(
                out.ledger.layers.iter().map(|l| l.tokens).sum::<usize>(),
                out.ledger.used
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
