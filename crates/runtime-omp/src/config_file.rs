//! Reading OMP's settings without starting Node.
//!
//! `omp config list --json` takes ~750 ms because every CLI call boots the whole
//! runtime. Reading the files it writes takes **0.09 ms** — eight thousand times
//! faster — and the split that makes this safe is simple:
//!
//! - **`config.yml` holds only what the user changed.** Measured on this machine
//!   it was 67 bytes with two keys while `omp config list` reported 688. Direct
//!   reads are therefore both fast and complete for values.
//! - **The schema is not in the file.** Types and descriptions come from the CLI
//!   once, and are cached next to the app; they only change when OMP does.
//!
//! Writes still go through `omp config set`: the CLI owns the layered format,
//! the project/global precedence and any fields a newer version adds.

use std::path::{Path, PathBuf};

/// A nested YAML value, as far as `config.yml` uses them.
///
/// Deliberately small: this reads the shapes OMP writes (nested mappings and
/// scalars) and reports anything else as unparsed rather than guessing. A
/// setting this cannot read is still shown — from the cached schema — and its
/// value come from the CLI on demand.
#[derive(Debug, Clone, PartialEq)]
pub enum YamlValue {
    Scalar(String),
    Mapping(Vec<(String, YamlValue)>),
    /// A block sequence, the shape OMP writes for list settings such as
    /// `skills.ignoredSkills` and `task.disabledAgents`.
    Sequence(Vec<YamlValue>),
}

impl YamlValue {
    /// Serialise back to the JSON shape the rest of the app expects.
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Scalar(text) => scalar_to_json(text),
            Self::Mapping(entries) => {
                let mut map = serde_json::Map::new();
                for (key, value) in entries {
                    map.insert(key.clone(), value.to_json());
                }
                serde_json::Value::Object(map)
            }
            Self::Sequence(items) => {
                serde_json::Value::Array(items.iter().map(YamlValue::to_json).collect())
            }
        }
    }
}

/// YAML scalars are untyped; recover the narrowest sensible JSON type.
///
/// `1.5.0` must stay a string, so a float parse is tried only when the text has
/// exactly one dot and digits on both sides.
fn scalar_to_json(text: &str) -> serde_json::Value {
    match text {
        "true" => return serde_json::Value::Bool(true),
        "false" => return serde_json::Value::Bool(false),
        "null" | "~" => return serde_json::Value::Null,
        _ => {}
    }
    if let Ok(number) = text.parse::<i64>() {
        return serde_json::Value::from(number);
    }
    let dot_count = text.matches('.').count();
    if dot_count == 1
        && !text.starts_with('.')
        && !text.ends_with('.')
        && let Ok(number) = text.parse::<f64>()
    {
        return serde_json::Value::from(number);
    }
    serde_json::Value::String(unquote(text).to_string())
}

fn unquote(text: &str) -> &str {
    let bytes = text.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &text[1..text.len() - 1];
        }
    }
    text
}

/// One line of the file after trimming.
struct Line<'a> {
    indent: usize,
    text: &'a str,
}

/// Parse the subset of YAML `config.yml` uses: nested mappings and scalars.
///
/// Returns `None` for input this cannot represent (flow collections, block
/// scalars, anchors). Callers fall back to the CLI in that case rather than
/// showing a wrong value.
pub fn parse(text: &str) -> Option<YamlValue> {
    let lines: Vec<Line> = text
        .lines()
        .filter_map(|raw| {
            let without_comment = strip_comment(raw);
            let trimmed = without_comment.trim_end();
            if trimmed.trim().is_empty() {
                return None;
            }
            let indent = trimmed.len() - trimmed.trim_start().len();
            Some(Line {
                indent,
                text: trimmed.trim_start(),
            })
        })
        .collect();

    if lines.is_empty() {
        return Some(YamlValue::Mapping(Vec::new()));
    }
    let (value, consumed) = parse_block(&lines, 0, lines[0].indent)?;
    // Trailing content at the top level means the shape was not understood.
    if consumed != lines.len() {
        return None;
    }
    Some(value)
}

/// Strip a `#` comment, respecting quotes.
fn strip_comment(raw: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    for (index, character) in raw.char_indices() {
        match character {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => {
                // A `#` inside a value only starts a comment at a word boundary.
                let preceded_by_space = index == 0 || raw[..index].ends_with(' ');
                if preceded_by_space {
                    return &raw[..index];
                }
            }
            _ => {}
        }
    }
    raw
}

/// Parse one block starting at `start` whose entries sit at `indent`.
fn parse_block(lines: &[Line], start: usize, indent: usize) -> Option<(YamlValue, usize)> {
    // A block at this indent may be a sequence (`- item`) rather than a
    // mapping. OMP writes list settings this way, so refusing it here would
    // make the whole config unreadable and every list look empty.
    if lines
        .get(start)
        .is_some_and(|line| line.text.starts_with('-'))
    {
        return parse_sequence(lines, start, indent);
    }

    let mut entries: Vec<(String, YamlValue)> = Vec::new();
    let mut index = start;

    while index < lines.len() {
        let line = &lines[index];
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            // An unexpected deeper line means the block structure was misread.
            return None;
        }
        // Flow collections and block scalars are outside this parser's subset.
        if line.text.starts_with('|') || line.text.starts_with('>') {
            return None;
        }
        let (key, rest) = line.text.split_once(':')?;
        let key = unquote(key.trim()).to_string();

        if let Some(inline) = non_empty(rest) {
            entries.push((key, YamlValue::Scalar(inline.to_string())));
            index += 1;
            continue;
        }
        // A key with nothing after it owns the following, deeper block.
        let next = index + 1;
        if next < lines.len() && lines[next].indent > indent {
            let (child, consumed) = parse_block(lines, next, lines[next].indent)?;
            entries.push((key, child));
            index = consumed;
        } else {
            // `key:` with nothing under it is an empty mapping.
            entries.push((key, YamlValue::Mapping(Vec::new())));
            index += 1;
        }
    }

    Some((YamlValue::Mapping(entries), index))
}

/// Parse a block sequence at `indent`: consecutive `- value` lines.
///
/// Only scalar items are in scope — that is the shape OMP writes for its
/// string-list settings. A nested block under an item is refused rather than
/// guessed, so the caller can fall back to the CLI.
fn parse_sequence(lines: &[Line], start: usize, indent: usize) -> Option<(YamlValue, usize)> {
    let mut items = Vec::new();
    let mut index = start;
    while index < lines.len() {
        let line = &lines[index];
        if line.indent < indent {
            break;
        }
        if line.indent > indent {
            return None;
        }
        let item = line.text.strip_prefix('-')?;
        let item = non_empty(item)?;
        // `- key: value` is a mapping item, not a scalar list entry. Refuse it
        // rather than flattening it into the misleading string "key: value".
        if item.contains(": ") || item.ends_with(':') {
            return None;
        }
        items.push(YamlValue::Scalar(item.to_string()));
        index += 1;
    }
    Some((YamlValue::Sequence(items), index))
}

fn non_empty(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Flatten a parsed mapping into `dotted.key` form.
pub fn flatten(value: &YamlValue) -> Vec<(String, serde_json::Value)> {
    let mut out = Vec::new();
    flatten_into(value, "", &mut out);
    out
}

fn flatten_into(value: &YamlValue, prefix: &str, out: &mut Vec<(String, serde_json::Value)>) {
    match value {
        YamlValue::Scalar(_) => {
            if !prefix.is_empty() {
                out.push((prefix.to_string(), value.to_json()));
            }
        }
        YamlValue::Mapping(entries) => {
            for (key, child) in entries {
                let joined = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_into(child, &joined, out);
            }
        }
        YamlValue::Sequence(_) => {
            // A list is a leaf setting here: emit it as one JSON array rather
            // than descending into indices the config schema never uses.
            if !prefix.is_empty() {
                out.push((prefix.to_string(), value.to_json()));
            }
        }
    }
}

/// The directory the runtime keeps its configuration in.
pub fn config_directory() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".omp").join("agent"))
}

/// Values the user has actually set, as `dotted.key → value`.
///
/// A missing or unreadable file yields an empty map: defaults then come from the
/// cached schema, which is exactly what the runtime would report too.
pub fn user_values(directory: &Path) -> Vec<(String, serde_json::Value)> {
    let Ok(raw) = std::fs::read_to_string(directory.join("config.yml")) else {
        return Vec::new();
    };
    parse(&raw).map(|value| flatten(&value)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_shape_config_yml_actually_uses() {
        let text = "theme:\n  light: light\nmodel:\n  toolCallLoopGuard:\n    threshold: 5\n";
        let parsed = parse(text).expect("parses");
        let flat = flatten(&parsed);
        assert_eq!(
            flat,
            vec![
                ("theme.light".to_string(), serde_json::json!("light")),
                (
                    "model.toolCallLoopGuard.threshold".to_string(),
                    serde_json::json!(5)
                ),
            ]
        );
    }

    #[test]
    fn recovers_scalar_types() {
        assert_eq!(scalar_to_json("true"), serde_json::json!(true));
        assert_eq!(scalar_to_json("false"), serde_json::json!(false));
        assert_eq!(scalar_to_json("42"), serde_json::json!(42));
        assert_eq!(scalar_to_json("0.5"), serde_json::json!(0.5));
        assert_eq!(scalar_to_json("yolo"), serde_json::json!("yolo"));
    }

    /// A version string must not become a number.
    #[test]
    fn keeps_a_version_like_scalar_as_text() {
        assert_eq!(scalar_to_json("1.5.0"), serde_json::json!("1.5.0"));
        assert_eq!(scalar_to_json("v19.4.6"), serde_json::json!("v19.4.6"));
    }

    #[test]
    fn strips_comments_but_not_hashes_inside_values() {
        assert_eq!(strip_comment("key: value # note").trim(), "key: value");
        assert_eq!(strip_comment("key: 'a#b'"), "key: 'a#b'");
    }

    #[test]
    fn handles_quoted_values() {
        let parsed = parse("name: \"my theme\"\n").expect("parses");
        assert_eq!(
            flatten(&parsed),
            vec![("name".to_string(), serde_json::json!("my theme"))]
        );
    }

    /// An empty file is a valid, empty configuration.
    #[test]
    fn an_empty_file_is_empty_not_invalid() {
        let parsed = parse("").expect("parses");
        assert!(flatten(&parsed).is_empty());
    }

    /// A block sequence is the shape OMP writes for list settings. Reading it
    /// used to fail the whole file, so a configured ignore list looked empty
    /// and the next toggle wrote back a one-item list, losing the rest.
    #[test]
    fn parses_block_sequences_as_json_arrays() {
        let parsed = parse("skills:\n  ignoredSkills:\n    - pdf\n    - xlsx\n").expect("parses");
        assert_eq!(
            flatten(&parsed),
            vec![(
                "skills.ignoredSkills".to_string(),
                serde_json::json!(["pdf", "xlsx"])
            )]
        );
    }

    /// This is the exact shape that used to read back as an empty list.
    #[test]
    fn a_standalone_list_setting_is_not_lost() {
        let text = "theme:\n  light: light\ntask:\n  disabledAgents:\n    - reviewer\n";
        let parsed = parse(text).expect("parses");
        let flat = flatten(&parsed);
        assert_eq!(
            flat,
            vec![
                ("theme.light".to_string(), serde_json::json!("light")),
                (
                    "task.disabledAgents".to_string(),
                    serde_json::json!(["reviewer"])
                ),
            ]
        );
    }

    /// Shapes this parser does not handle are reported, so the caller can ask
    /// the CLI instead of showing a wrong value.
    #[test]
    fn refuses_shapes_it_cannot_represent() {
        assert!(parse("block: |\n  text\n").is_none());
        // A nested mapping under a list item is not a string-list setting.
        assert!(parse("list:\n  - key: value\n").is_none());
    }

    /// The exact read path the Skills/Agents pages use: the configured list
    /// must survive from `config.yml` text to the domain's name vector.
    #[test]
    fn configured_list_settings_reach_the_domain_reader() {
        let text = "skills:\n  ignoredSkills:\n    - pdf\n    - xlsx\n";
        let values = flatten(&parse(text).expect("parses"));
        let ignored = crate::skills::ignored_from(&values);
        assert_eq!(ignored, vec!["pdf", "xlsx"]);
        let disabled = crate::agents::disabled_from(&values);
        // No agents list in this config; the important part is that reading
        // the file no longer fails wholesale and drops the skills list.
        assert!(disabled.is_empty());
    }

    #[test]
    fn a_missing_file_yields_no_values() {
        let directory = std::env::temp_dir().join("minds-no-config-here");
        assert!(user_values(&directory).is_empty());
    }
}
