//! Local diagnostics.
//!
//! Nothing here is sent anywhere: the log is a file the user can open, and the
//! whole point is that a bug report has something to stand on. The reason this
//! exists at all is that a shipped build printed *nothing* — every investigation
//! during development started by noticing an empty output file, which meant the
//! only available evidence was a screenshot.
//!
//! Rules this module keeps:
//! - the file lives under the app's own data directory, never next to OMP's;
//! - it is rotated, so a long-running app cannot fill the disk;
//! - anything that looks like a credential is redacted before it is written,
//!   because runtime errors quote their arguments and providers put keys there.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Largest log kept before rotating to `minds.log.1`.
const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// One file, appended to under a lock.
///
/// A `Mutex` rather than a channel: writes are rare (a handful per second at
/// most) and blocking on one is cheaper than the machinery to queue it.
static SINK: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Start logging to `<directory>/minds.log`.
///
/// A failure here is swallowed on purpose: diagnostics must never be the reason
/// the app does not start.
pub fn init(directory: &Path) {
    let _ = std::fs::create_dir_all(directory);
    let path = directory.join("minds.log");
    let _ = rotate_if_large(&path);
    if let Ok(mut sink) = SINK.lock() {
        *sink = Some(path.clone());
    }
    // A first line with the version makes a pasted log identifiable.
    info(
        "app",
        &format!("Minds {} starting", env!("CARGO_PKG_VERSION")),
    );
}

/// Where the log is being written, for a "reveal diagnostics" action.
pub fn log_path() -> Option<PathBuf> {
    SINK.lock().ok().and_then(|sink| sink.clone())
}

/// Append one line.
pub fn info(scope: &str, message: &str) {
    write("INFO", scope, message);
}

/// Append a warning.
pub fn warn(scope: &str, message: &str) {
    write("WARN", scope, message);
}

/// Append an error.
pub fn error(scope: &str, message: &str) {
    write("ERROR", scope, message);
}

fn write(level: &str, scope: &str, message: &str) {
    let Ok(sink) = SINK.lock() else { return };
    let Some(path) = sink.as_ref() else { return };
    // One line per entry: a multi-line message would break the "one event per
    // line" property that makes the file greppable.
    let flattened = message.replace('\n', " ⏎ ");
    let line = format!(
        "{} {level:<5} {scope}: {}\n",
        timestamp(),
        redact(&flattened)
    );
    // Rotate during the run too, not only at startup: a long session must
    // not grow the file without bound.
    let _ = rotate_if_large(path);
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let _ = file.write_all(line.as_bytes());
}

/// Move the log aside once it passes the size limit.
fn rotate_if_large(path: &Path) -> std::io::Result<()> {
    let Ok(metadata) = std::fs::metadata(path) else {
        return Ok(());
    };
    if metadata.len() < MAX_BYTES {
        return Ok(());
    }
    let previous = path.with_extension("log.1");
    let _ = std::fs::remove_file(&previous);
    std::fs::rename(path, previous)
}

/// A UTC timestamp in a form that sorts lexicographically.
///
/// Written by hand rather than pulling in a time crate for one format string.
fn timestamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs();
    let millis = now.subsec_millis();
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    let second_of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        second_of_day / 3_600,
        (second_of_day % 3_600) / 60,
        second_of_day % 60
    )
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_position = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_position + 2) / 5 + 1) as u32;
    let month = if month_position < 10 {
        month_position + 3
    } else {
        month_position - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Replace anything that looks like a credential.
///
/// Runtime errors quote their arguments, and a provider configuration error can
/// carry a key. Redaction is by pattern rather than by value: this module never
/// sees a key list, so it recognises the shapes keys take.
pub fn redact(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    // Set when the previous token was a credential *header* (`Authorization:`),
    // which carries its value in the next token rather than after the colon.
    let mut swallow_next = false;
    for token in text.split_inclusive(|character: char| character.is_whitespace()) {
        let trimmed = token.trim_end();
        let trailing = &token[trimmed.len()..];
        if swallow_next {
            result.push_str("<redacted>");
            result.push_str(trailing);
            swallow_next = false;
            continue;
        }
        if trimmed.is_empty() {
            result.push_str(trailing);
            continue;
        }
        match redact_token(trimmed) {
            Some(replacement) => {
                // A header like `Authorization:` carries its value in the next
                // token, so that token is consumed too — otherwise the secret
                // survives right after the redaction marker.
                swallow_next = replacement.ends_with("<redacted>")
                    && (trimmed.ends_with(':') || trimmed.ends_with('='));
                result.push_str(&replacement);
            }
            None => result.push_str(trimmed),
        }
        result.push_str(trailing);
    }
    result
}

/// A single whitespace-free token, redacted when it is a credential.
fn redact_token(token: &str) -> Option<String> {
    // `sk-…`, `sk-proj-…`, `xoxb-…`, and the long random strings providers use.
    let lower = token.to_ascii_lowercase();
    let looks_like_key = lower.starts_with("sk-")
        || lower.starts_with("xoxb-")
        || lower.starts_with("xoxp-")
        || lower.starts_with("ghp_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("aiza")
        || (token.len() >= 32
            && token.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '-' || character == '_'
            })
            && !token.contains('/'));
    if looks_like_key {
        return Some("<redacted>".to_string());
    }
    // `key=value` / `KEY: value` spilled from an error message.
    for separator in ['=', ':'] {
        if let Some((name, _value)) = token.split_once(separator) {
            let name = name.to_ascii_lowercase();
            let sensitive = [
                "key",
                "token",
                "secret",
                "password",
                "authorization",
                "bearer",
            ]
            .iter()
            .any(|needle| name.contains(needle));
            if sensitive {
                return Some(format!("{name}{separator}<redacted>"));
            }
        }
    }
    None
}

/// Bundle the log with the facts a bug report needs, into one text file.
///
/// Deliberately a plain text file rather than a zip: the user can read it before
/// sending it, which is the whole reason it is offered. Secrets are already
/// redacted on the way in; this adds the environment facts that are otherwise the
/// first three questions of any report.
pub fn diagnostics_report() -> String {
    let mut out = String::new();
    out.push_str(
        "Minds diagnostics
",
    );
    out.push_str(&format!(
        "version: {}
",
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str(&format!(
        "os: {} {}
",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    out.push_str(&format!(
        "log: {}
",
        log_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "off".into())
    ));

    match minds_runtime::locate() {
        Some(info) => {
            let version = info
                .version
                .map(|version| version.raw)
                .unwrap_or_else(|| "unknown".into());
            out.push_str(&format!(
                "omp: {} (v{version}, {})
",
                info.path.display(),
                info.source.as_str()
            ));
        }
        None => out.push_str(
            "omp: not found
",
        ),
    }

    out.push_str(
        "
--- log ---
",
    );
    match log_path().and_then(|path| std::fs::read_to_string(path).ok()) {
        Some(text) => {
            // Every line is already one event, so no formatting is needed here.
            out.push_str(&text);
        }
        None => out.push_str(
            "(no log)
",
        ),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_a_provider_key() {
        let text = "request failed with sk-proj-abcdef123456 signed in";
        assert!(redact(text).contains("<redacted>"));
        assert!(!redact(text).contains("sk-proj-abcdef123456"));
    }

    #[test]
    fn redacts_a_key_value_pair() {
        assert_eq!(redact("api_key=abc123"), "api_key=<redacted>");
        assert_eq!(
            redact("Authorization: BearerXYZ"),
            "authorization:<redacted> <redacted>"
        );
    }

    #[test]
    fn keeps_ordinary_text_untouched() {
        let text = "no such option: --approval-mode";
        assert_eq!(redact(text), text);
    }

    #[test]
    fn keeps_a_path_untouched() {
        // A path is long but contains separators, so it is not a key.
        let text = "/home/user/.omp/agent/config.yml";
        assert_eq!(redact(text), text);
    }

    #[test]
    fn a_timestamp_is_iso_and_sorts() {
        let stamp = timestamp();
        assert!(stamp.ends_with('Z'));
        assert_eq!(stamp.len(), 24, "{stamp}");
        assert!(stamp.starts_with("20"), "{stamp}");
    }

    #[test]
    fn civil_dates_match_known_values() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(18_993), (2022, 1, 1));
    }
}
