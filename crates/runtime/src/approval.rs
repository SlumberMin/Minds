//! Host-side approval adjudication (ADR-0012, GitHub #4).
//!
//! An approval card is drawn by the renderer, but whether an answer may leave
//! is decided here. Three things are checked against the same request:
//!
//! - **option semantics** — the answer must name one of the request's own
//!   choices, and only an explicit denial needs no further review;
//! - **path rules** — the user's read / write / delete table, first match wins,
//!   combined with the global approval mode;
//! - **lifecycle hooks** — `PermissionRequest` scripts, run once, at answer time.
//!
//! The host can only tighten: it refuses to forward an approving answer, never
//! approves on the user's behalf and never rewrites what they chose.
//!
//! Nothing here knows about any runtime's wire format: the inputs are domain
//! types from [`crate::domain`] and hook specs from [`crate::hooks`].

use serde::{Deserialize, Serialize};

use crate::domain::{
    ApprovalChoice, ApprovalIntent, PathAccess, PathAccessKind, UiAnswer, UiRequest,
};
use crate::hooks::{HookDecision, HookEvent, HookInput, HookPath, HookReport, HookSpec, run_hooks};

use PathDecision::{Allow, Ask, Deny};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathAction {
    Read,
    Write,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PathDecision {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleSource {
    Preset,
    Custom,
}

/// One row of the user's table: a path plus a decision per action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathRule {
    pub id: String,
    pub source: RuleSource,
    /// `~`-relative or absolute; `/` and `\` are both accepted.
    pub path: String,
    pub is_directory: bool,
    pub read: PathDecision,
    pub write: PathDecision,
    pub delete: PathDecision,
}

impl PathRule {
    fn decision(&self, action: PathAction) -> PathDecision {
        match action {
            PathAction::Read => self.read,
            PathAction::Write => self.write,
            PathAction::Delete => self.delete,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathRuleSet {
    pub preset_version: u32,
    /// True once the user edited, removed or reordered a preset.
    pub customized: bool,
    pub rules: Vec<PathRule>,
}

/// Version of the shipped preset list below.
pub const PRESET_VERSION: u32 = 1;

/// Credentials and shell profiles most worth guarding.
pub fn preset_rules() -> Vec<PathRule> {
    vec![
        preset("ssh-pub", "~/.ssh/*.pub", false, Allow, Ask, Ask),
        preset("ssh-config", "~/.ssh/config", false, Allow, Ask, Ask),
        preset("ssh", "~/.ssh/", true, Ask, Ask, Deny),
        preset("gnupg", "~/.gnupg/", true, Ask, Ask, Deny),
        preset("aws", "~/.aws/", true, Ask, Ask, Deny),
        preset("kube", "~/.kube/", true, Ask, Ask, Deny),
        preset(
            "git-credentials",
            "~/.git-credentials",
            false,
            Ask,
            Ask,
            Deny,
        ),
        preset("npmrc", "~/.npmrc", false, Ask, Ask, Ask),
        preset("bashrc", "~/.bashrc", false, Allow, Ask, Ask),
        preset("zshrc", "~/.zshrc", false, Allow, Ask, Ask),
        preset(
            "ps-profile",
            "~/Documents/PowerShell/",
            true,
            Allow,
            Ask,
            Ask,
        ),
    ]
}

fn preset(
    id: &str,
    path: &str,
    is_directory: bool,
    read: PathDecision,
    write: PathDecision,
    delete: PathDecision,
) -> PathRule {
    PathRule {
        id: format!("file-preset-{id}"),
        source: RuleSource::Preset,
        path: path.to_owned(),
        is_directory,
        read,
        write,
        delete,
    }
}

pub fn default_rule_set() -> PathRuleSet {
    PathRuleSet {
        preset_version: PRESET_VERSION,
        customized: false,
        rules: preset_rules(),
    }
}

/// Take newer shipped presets, unless the user has made the presets their own.
pub fn upgrade_presets(set: PathRuleSet) -> PathRuleSet {
    if set.preset_version >= PRESET_VERSION {
        return set;
    }
    if set.customized {
        return PathRuleSet {
            preset_version: PRESET_VERSION,
            ..set
        };
    }
    reset_presets(&set)
}

/// Back to the shipped presets; the user's own rules stay, in front.
pub fn reset_presets(set: &PathRuleSet) -> PathRuleSet {
    let mut rules: Vec<PathRule> = set
        .rules
        .iter()
        .filter(|rule| rule.source == RuleSource::Custom)
        .cloned()
        .collect();
    rules.extend(preset_rules());
    PathRuleSet {
        preset_version: PRESET_VERSION,
        customized: false,
        rules,
    }
}

/// What the user picked in the wizard, as far as this table is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PolicyMode {
    ReadOnly,
    #[default]
    AskBeforeWrite,
    Yolo,
}

/// Everything the host needs to judge an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPolicy {
    pub mode: PolicyMode,
    pub rules: PathRuleSet,
    #[serde(default)]
    pub hooks: Vec<HookSpec>,
}

impl Default for ApprovalPolicy {
    fn default() -> Self {
        Self {
            mode: PolicyMode::default(),
            rules: default_rule_set(),
            hooks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchOptions {
    pub home: String,
    /// Windows paths compare case-insensitively.
    pub case_insensitive: bool,
}

impl MatchOptions {
    /// A drive-letter or UNC home means Windows path semantics.
    pub fn for_home(home: impl Into<String>) -> Self {
        let home = home.into();
        let bytes = home.as_bytes();
        let case_insensitive =
            (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
                || home.starts_with("\\\\");
        Self {
            home,
            case_insensitive,
        }
    }
}

/// Expand `~`, unify separators, collapse repeats, drop a trailing separator.
pub fn normalize_path(path: &str, opts: &MatchOptions) -> String {
    let mut text = path.trim().replace('\\', "/");
    if text == "~" || text.starts_with("~/") {
        let home = opts.home.replace('\\', "/");
        text = format!("{}{}", home.trim_end_matches('/'), &text[1..]);
    }

    let mut collapsed = String::with_capacity(text.len());
    let mut previous_was_slash = false;
    for character in text.chars() {
        let slash = character == '/';
        if !slash || !previous_was_slash {
            collapsed.push(character);
        }
        previous_was_slash = slash;
    }

    if collapsed.len() > 1 && collapsed.ends_with('/') && !is_drive_root(&collapsed) {
        collapsed.pop();
    }
    let collapsed = resolve_dot_segments(&collapsed);
    if opts.case_insensitive {
        collapsed.to_lowercase()
    } else {
        collapsed
    }
}

/// Resolve `.`/`..` segments lexically (no filesystem access): `..` pops the
/// previous normal segment, and is dropped at an absolute root. Without this,
/// `~/x/../.ssh/id_rsa` slips past sensitive-path rules keyed on the literal
/// segments.
pub fn resolve_dot_segments(path: &str) -> String {
    let bytes = path.as_bytes();
    let (prefix, rest) = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        (&path[..2], &path[2..])
    } else if path.starts_with('/') {
        ("/", path)
    } else {
        ("", path)
    };
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if matches!(parts.last(), Some(&last) if last != "..") {
                    parts.pop();
                } else if prefix.is_empty() {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    match prefix {
        "/" => format!("/{joined}"),
        _ if prefix.len() == 2 => {
            if joined.is_empty() {
                format!("{prefix}/")
            } else {
                format!("{prefix}/{joined}")
            }
        }
        _ => joined,
    }
}

fn is_drive_root(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/'
}

/// `*` matches within one path segment; nothing else is special.
fn glob_match(pattern: &str, target: &str) -> bool {
    fn matches(pattern: &[char], target: &[char]) -> bool {
        match pattern.split_first() {
            None => target.is_empty(),
            Some(('*', rest)) => {
                let mut consumed = 0;
                loop {
                    if matches(rest, &target[consumed..]) {
                        return true;
                    }
                    match target.get(consumed) {
                        Some('/') | None => return false,
                        Some(_) => consumed += 1,
                    }
                }
            }
            Some((expected, rest)) => match target.split_first() {
                Some((actual, rest_of_target)) if expected == actual => {
                    matches(rest, rest_of_target)
                }
                _ => false,
            },
        }
    }

    let pattern: Vec<char> = pattern.chars().collect();
    let target: Vec<char> = target.chars().collect();
    matches(&pattern, &target)
}

pub fn rule_matches(rule: &PathRule, target: &str, opts: &MatchOptions) -> bool {
    let target = normalize_path(target, opts);
    let rule_path = normalize_path(&rule.path, opts);
    if rule.is_directory {
        return target == rule_path || target.starts_with(&format!("{rule_path}/"));
    }
    if rule_path.contains('*') {
        return glob_match(&rule_path, &target);
    }
    target == rule_path
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub decision: PathDecision,
    /// The rule that decided, as written in the table; `None` for the fallback.
    pub rule: Option<String>,
}

fn fallback(action: PathAction) -> PathDecision {
    match action {
        PathAction::Read => PathDecision::Allow,
        PathAction::Write | PathAction::Delete => PathDecision::Ask,
    }
}

/// First matching rule decides; otherwise read is allowed and writes ask.
pub fn evaluate(
    set: &PathRuleSet,
    target: &str,
    action: PathAction,
    opts: &MatchOptions,
) -> Evaluation {
    for rule in &set.rules {
        if rule_matches(rule, target, opts) {
            return Evaluation {
                decision: rule.decision(action),
                rule: Some(rule.path.clone()),
            };
        }
    }
    Evaluation {
        decision: fallback(action),
        rule: None,
    }
}

/// Combine a rule's decision with the global mode.
///
/// A `deny` is never loosened. Read-only turns every write and delete into a
/// deny. `yolo` turns `ask` into `allow`, because the runtime would not have
/// asked at all and showing "ask" would be a promise the app cannot keep.
pub fn effective_decision(
    mode: PolicyMode,
    action: PathAction,
    decision: PathDecision,
) -> PathDecision {
    if decision == PathDecision::Deny {
        return PathDecision::Deny;
    }
    if mode == PolicyMode::ReadOnly && action != PathAction::Read {
        return PathDecision::Deny;
    }
    if mode == PolicyMode::Yolo && decision == PathDecision::Ask {
        return PathDecision::Allow;
    }
    decision
}

/// An approval the runtime is blocked on, as the host recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub request_id: String,
    pub tool: String,
    pub call_id: Option<String>,
    pub choices: Vec<ApprovalChoice>,
    pub paths: Vec<PathAccess>,
}

impl PendingApproval {
    pub fn from_request(request: &UiRequest) -> Option<Self> {
        let UiRequest::Approval {
            request_id,
            tool,
            call_id,
            choices,
            paths,
            ..
        } = request
        else {
            return None;
        };
        Some(Self {
            request_id: request_id.clone(),
            tool: tool.clone(),
            call_id: call_id.clone(),
            choices: choices.clone(),
            paths: paths.clone(),
        })
    }

    pub fn choice(&self, id: &str) -> Option<&ApprovalChoice> {
        self.choices.iter().find(|choice| choice.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathVerdict {
    pub path: String,
    pub access: PathAccessKind,
    pub decision: PathDecision,
    pub rule: Option<String>,
}

fn action_of(access: PathAccessKind) -> PathAction {
    match access {
        PathAccessKind::Read => PathAction::Read,
        PathAccessKind::Write => PathAction::Write,
    }
}

/// What the table says about every path the runtime named.
pub fn path_verdicts(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    opts: &MatchOptions,
) -> Vec<PathVerdict> {
    pending
        .paths
        .iter()
        .map(|entry| {
            let action = action_of(entry.access);
            let evaluation = evaluate(&policy.rules, &entry.path, action, opts);
            // The same decision function tool permissions use (S8); the
            // approval mode then adjusts it exactly as before.
            let verdict = decide::decide(&decide::DecisionInput {
                paths: vec![(evaluation.decision, entry.path.clone())],
                ..Default::default()
            });
            PathVerdict {
                path: entry.path.clone(),
                access: entry.access,
                decision: effective_decision(policy.mode, action, verdict.decision),
                rule: evaluation.rule,
            }
        })
        .collect()
}

/// What the card may show before the user answers: no hooks have run yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalPreview {
    pub paths: Vec<PathVerdict>,
    /// Choice ids the host would refuse; the card disables exactly these.
    pub blocked_choices: Vec<String>,
}

pub fn preview(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    opts: &MatchOptions,
) -> ApprovalPreview {
    let paths = path_verdicts(policy, pending, opts);
    let denied = paths
        .iter()
        .any(|verdict| verdict.decision == PathDecision::Deny);
    let blocked_choices = if denied {
        pending
            .choices
            .iter()
            .filter(|choice| choice.intent != ApprovalIntent::Deny)
            .map(|choice| choice.id.clone())
            .collect()
    } else {
        Vec::new()
    };
    ApprovalPreview {
        paths,
        blocked_choices,
    }
}

/// Why the host refused to forward an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "source",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum Refusal {
    /// The answer named something that is not one of this request's choices.
    UnknownOption {
        value: String,
    },
    /// The answer's shape cannot answer an approval at all.
    UnexpectedAnswer,
    PathRule {
        path: String,
        rule: Option<String>,
    },
    Hook {
        hook_id: String,
        reason: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerReview {
    pub intent: ApprovalIntent,
    pub refusal: Option<Refusal>,
    pub paths: Vec<PathVerdict>,
    /// Present only when hooks actually ran.
    pub hooks: Option<HookReport>,
}

impl AnswerReview {
    pub fn forwarded(&self) -> bool {
        self.refusal.is_none()
    }
}

fn hook_input(pending: &PendingApproval, session_id: Option<&str>) -> HookInput {
    HookInput {
        event: HookEvent::PermissionRequest,
        session_id: session_id.map(str::to_owned),
        tool: Some(pending.tool.clone()),
        call_id: pending.call_id.clone(),
        paths: pending
            .paths
            .iter()
            .map(|entry| HookPath {
                access: match entry.access {
                    PathAccessKind::Read => "read".to_owned(),
                    PathAccessKind::Write => "write".to_owned(),
                },
                path: entry.path.clone(),
            })
            .collect(),
    }
}

/// Judge one answer against the request the host itself recorded.
///
/// Hooks run only when the answer could actually allow something: a denial is
/// forwarded untouched, and a path rule that already refuses needs no script.
/// Every call is recorded in the audit log ([`read_audit_log`]) — the log is a
/// sidecar that never intervenes.
pub fn review_answer(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    answer: &UiAnswer,
    opts: &MatchOptions,
    session_id: Option<&str>,
) -> AnswerReview {
    let result = review_answer_inner(policy, pending, answer, opts, session_id);
    record_audit(AuditEntry {
        timestamp_us: now_micros(),
        session_id: session_id.map(str::to_owned),
        request_id: pending.request_id.clone(),
        intent: result.intent,
        accepted: result.refusal.is_none(),
        refusal: result
            .refusal
            .as_ref()
            .map(|refusal| format!("{refusal:?}")),
    });
    result
}

fn review_answer_inner(
    policy: &ApprovalPolicy,
    pending: &PendingApproval,
    answer: &UiAnswer,
    opts: &MatchOptions,
    session_id: Option<&str>,
) -> AnswerReview {
    let paths = path_verdicts(policy, pending, opts);
    let refused = |intent: ApprovalIntent, refusal: Refusal| AnswerReview {
        intent,
        refusal: Some(refusal),
        paths: paths.clone(),
        hooks: None,
    };

    if answer.request_id() != &pending.request_id {
        return refused(ApprovalIntent::Unknown, Refusal::UnexpectedAnswer);
    }

    let chosen = match answer {
        UiAnswer::Choice { value, .. } => match pending.choice(value) {
            Some(choice) => choice.clone(),
            None => {
                return refused(
                    ApprovalIntent::Unknown,
                    Refusal::UnknownOption {
                        value: value.clone(),
                    },
                );
            }
        },
        UiAnswer::Cancel { .. } => {
            return AnswerReview {
                intent: ApprovalIntent::Deny,
                refusal: None,
                paths,
                hooks: None,
            };
        }
        _ => return refused(ApprovalIntent::Unknown, Refusal::UnexpectedAnswer),
    };

    let intent = chosen.intent;
    if intent == ApprovalIntent::Deny {
        return AnswerReview {
            intent,
            refusal: None,
            paths,
            hooks: None,
        };
    }

    if let Some(verdict) = paths
        .iter()
        .find(|verdict| verdict.decision == PathDecision::Deny)
    {
        return refused(
            intent,
            Refusal::PathRule {
                path: verdict.path.clone(),
                rule: verdict.rule.clone(),
            },
        );
    }

    let report = run_hooks(&policy.hooks, &hook_input(pending, session_id));
    let refusal = report
        .verdicts
        .iter()
        .find(|verdict| verdict.decision == HookDecision::Deny)
        .map(|verdict| Refusal::Hook {
            hook_id: verdict.hook_id.clone(),
            reason: verdict.reason.clone(),
        });
    AnswerReview {
        intent,
        refusal,
        paths,
        hooks: Some(report),
    }
}

fn now_micros() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64
}

/// One entry in the approval audit trail.
///
/// Recorded for every `review_answer` call, whether the answer was accepted or
/// refused. The audit log is a sidecar: it never intervenes, only observes.
/// The host reads it via [`drain_audit_log`] to persist or display it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub timestamp_us: i64,
    pub session_id: Option<String>,
    pub request_id: String,
    pub intent: ApprovalIntent,
    pub accepted: bool,
    pub refusal: Option<String>,
}

static AUDIT_LOG: std::sync::LazyLock<std::sync::Mutex<Vec<AuditEntry>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));

/// How many audit entries are kept before old ones are evicted.
const AUDIT_LOG_CAPACITY: usize = 1024;

fn record_audit(entry: AuditEntry) {
    let mut log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return,
    };
    log.push(entry);
    while log.len() > AUDIT_LOG_CAPACITY {
        log.remove(0);
    }
}

/// Take all accumulated audit entries, clearing the log.
pub fn drain_audit_log() -> Vec<AuditEntry> {
    let mut log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return Vec::new(),
    };
    std::mem::take(&mut *log)
}

/// Read the audit log without clearing it.
pub fn read_audit_log() -> Vec<AuditEntry> {
    let log = match AUDIT_LOG.lock() {
        Ok(log) => log,
        Err(_) => return Vec::new(),
    };
    log.clone()
}

#[path = "approval/decide.rs"]
pub mod decide;

#[cfg(test)]
#[path = "approval/tests.rs"]
mod tests;
