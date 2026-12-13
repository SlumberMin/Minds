use serde::{Deserialize, Serialize};

use crate::hooks::HookSpec;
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
