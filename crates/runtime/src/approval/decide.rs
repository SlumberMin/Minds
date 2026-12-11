//! The one security decision function (S8, ADR-0018).
//!
//! Path approval (approval cards) and tool permission (ToolGateway) both feed
//! their facts into [`decide`], which walks the single table
//! [`EVALUATION_ORDER`]. The first stage with an opinion decides, with two
//! rules shared by every caller:
//!
//! - the path stage takes the strictest decision over all paths, and a path
//!   `allow` does not decide — it only means "no objection", so later stages
//!   (tool rules, mode) still apply;
//! - when no stage has an opinion the call is allowed.

use super::PathDecision;

/// One row of the evaluation table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Rules nothing may override (e.g. a tool requiring admin).
    Hardcoded,
    /// The user's path table, over every path the call names.
    PathRule,
    /// Temporary allows / denies for this session.
    SessionOverride,
    /// Per-tool rules from the tools page.
    ToolRule,
    /// What the tool's annotations imply (destructive → ask, read-only → allow).
    Annotation,
    /// The global policy mode.
    Mode,
    /// Nothing had an opinion.
    Default,
}

/// The order every decision is evaluated in; the single source of truth.
pub const EVALUATION_ORDER: [Stage; 6] = [
    Stage::Hardcoded,
    Stage::PathRule,
    Stage::SessionOverride,
    Stage::ToolRule,
    Stage::Annotation,
    Stage::Mode,
];

/// An opinion with the reason shown to the user or the model.
pub type Opinion = (PathDecision, String);

/// The facts a caller knows; `None` / empty means "no opinion".
#[derive(Debug, Clone, Default)]
pub struct DecisionInput {
    /// A hardcoded refusal reason.
    pub hardcoded_deny: Option<String>,
    /// The path table's decision for each path the call names.
    pub paths: Vec<Opinion>,
    pub session: Option<Opinion>,
    pub tool_rule: Option<Opinion>,
    pub annotation: Option<Opinion>,
    pub mode: Option<Opinion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub decision: PathDecision,
    pub stage: Stage,
    pub reason: String,
}

fn rank(decision: PathDecision) -> u8 {
    match decision {
        PathDecision::Allow => 0,
        PathDecision::Ask => 1,
        PathDecision::Deny => 2,
    }
}

fn opinion(input: &DecisionInput, stage: Stage) -> Option<Opinion> {
    match stage {
        Stage::Hardcoded => input
            .hardcoded_deny
            .clone()
            .map(|reason| (PathDecision::Deny, reason)),
        Stage::PathRule => input
            .paths
            .iter()
            .max_by_key(|(decision, _)| rank(*decision))
            .filter(|(decision, _)| *decision != PathDecision::Allow)
            .cloned(),
        Stage::SessionOverride => input.session.clone(),
        Stage::ToolRule => input.tool_rule.clone(),
        Stage::Annotation => input.annotation.clone(),
        Stage::Mode => input.mode.clone(),
        Stage::Default => None,
    }
}

/// Walk [`EVALUATION_ORDER`]; the first opinion decides.
pub fn decide(input: &DecisionInput) -> Verdict {
    for stage in EVALUATION_ORDER {
        if let Some((decision, reason)) = opinion(input, stage) {
            return Verdict {
                decision,
                stage,
                reason,
            };
        }
    }
    Verdict {
        decision: PathDecision::Allow,
        stage: Stage::Default,
        reason: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PathDecision::{Allow, Ask, Deny};

    fn o(d: PathDecision, r: &str) -> Option<Opinion> {
        Some((d, r.to_owned()))
    }

    #[test]
    fn the_table_order_is_fixed() {
        assert_eq!(
            EVALUATION_ORDER,
            [
                Stage::Hardcoded,
                Stage::PathRule,
                Stage::SessionOverride,
                Stage::ToolRule,
                Stage::Annotation,
                Stage::Mode,
            ]
        );
    }

    #[test]
    fn hardcoded_beats_everything() {
        let v = decide(&DecisionInput {
            hardcoded_deny: Some("admin".into()),
            session: o(Allow, "s"),
            mode: o(Allow, "yolo"),
            ..Default::default()
        });
        assert_eq!((v.decision, v.stage), (Deny, Stage::Hardcoded));
    }

    #[test]
    fn a_path_deny_cannot_be_lifted_by_session_or_tool_rules() {
        let v = decide(&DecisionInput {
            paths: vec![(Allow, "a".into()), (Deny, "b".into()), (Ask, "c".into())],
            session: o(Allow, "s"),
            tool_rule: o(Allow, "t"),
            ..Default::default()
        });
        assert_eq!(
            (v.decision, v.stage, v.reason.as_str()),
            (Deny, Stage::PathRule, "b")
        );
    }

    #[test]
    fn a_path_allow_does_not_decide() {
        let v = decide(&DecisionInput {
            paths: vec![(Allow, "a".into())],
            tool_rule: o(Ask, "t"),
            ..Default::default()
        });
        assert_eq!((v.decision, v.stage), (Ask, Stage::ToolRule));
    }

    #[test]
    fn later_stages_only_decide_when_earlier_ones_are_silent() {
        let v = decide(&DecisionInput {
            annotation: o(Ask, "destructive"),
            mode: o(Allow, "yolo"),
            ..Default::default()
        });
        assert_eq!(v.stage, Stage::Annotation);
        let v = decide(&DecisionInput {
            mode: o(Deny, "read-only"),
            ..Default::default()
        });
        assert_eq!((v.decision, v.stage), (Deny, Stage::Mode));
    }

    #[test]
    fn silence_allows() {
        assert_eq!(decide(&DecisionInput::default()).stage, Stage::Default);
    }
}
