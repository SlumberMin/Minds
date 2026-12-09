//! One answer to "can this machine talk to a model right now".
//!
//! Engine discovery, the locked version range and whether any model is
//! configured used to be three separate questions asked from three places, and
//! they could disagree: the header dot said ready while the wizard still asked
//! for an install. This module answers them together so the UI has a single
//! state to render and a single action to offer per failure.

use minds_runtime::{RuntimeVersion, parse_version};
use serde::Serialize;

/// What the machine has, as far as the host can tell without starting a
/// session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EngineState {
    /// No usable `omp` executable.
    Missing,
    /// An executable was found, but outside the range `runtime.lock` pins.
    VersionMismatch,
    /// Found, and inside the pinned range.
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    pub path: Option<String>,
    /// The version `omp --version` reported, when it reported one.
    pub version: Option<String>,
    pub source: Option<String>,
    /// The pinned range, as text a person can read: `19.4.6` or `19.4.6 – 19.4.7`.
    pub expected: String,
    /// Models declared in `models.yml`; zero means no model is configured yet.
    pub model_count: usize,
    /// Providers declared in `models.yml`.
    pub provider_count: usize,
}

/// The pinned range, compiled in so a stale binary cannot accept a runtime its
/// RPC client was never matched against.
fn locked_range() -> (String, String) {
    const LOCK: &str = include_str!("../../../../../runtime.lock");
    let parsed = serde_json::from_str::<serde_json::Value>(LOCK).unwrap_or(serde_json::Value::Null);
    let text = |key: &str| {
        parsed
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    (text("minimum"), text("maximum"))
}

/// Whether `found` sits inside `minimum..=maximum`.
///
/// An unparseable version is treated as a mismatch: a runtime that will not
/// say what it is cannot be assumed to be the one this build was tested with.
fn version_in_range(found: Option<&str>, minimum: &str, maximum: &str) -> bool {
    let Some(found) = found.and_then(parse_version) else {
        return false;
    };
    let Some(minimum) = parse_version(minimum) else {
        return true;
    };
    let Some(maximum) = parse_version(maximum) else {
        return true;
    };
    let key = |version: &RuntimeVersion| (version.major, version.minor, version.patch);
    let found = key(&found);
    found >= key(&minimum) && found <= key(&maximum)
}

fn range_text(minimum: &str, maximum: &str) -> String {
    if minimum == maximum {
        minimum.to_string()
    } else {
        format!("{minimum} – {maximum}")
    }
}

/// Read what the engine can do, without starting a session.
pub fn status() -> EngineStatus {
    let (minimum, maximum) = locked_range();
    let expected = range_text(&minimum, &maximum);
    let (model_count, provider_count) = model_counts();

    let Some(info) = minds_runtime::locate() else {
        return EngineStatus {
            state: EngineState::Missing,
            path: None,
            version: None,
            source: None,
            expected,
            model_count,
            provider_count,
        };
    };

    let version = info.version.as_ref().map(|version| version.raw.clone());
    let state = if version_in_range(version.as_deref(), &minimum, &maximum) {
        EngineState::Ready
    } else {
        EngineState::VersionMismatch
    };
    EngineStatus {
        state,
        path: Some(info.path.display().to_string()),
        version,
        source: Some(info.source.as_str().to_string()),
        expected,
        model_count,
        provider_count,
    }
}

/// How many models and providers `models.yml` declares.
///
/// A file read rather than an `omp models ls` call: the point is to know whether
/// anything is configured, and this answers in well under a millisecond.
fn model_counts() -> (usize, usize) {
    let Some(directory) = minds_runtime_omp::config_file::config_directory() else {
        return (0, 0);
    };
    let Ok(raw) = std::fs::read_to_string(directory.join("models.yml")) else {
        return (0, 0);
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (0, 0);
    };
    let Some(providers) = parsed
        .get("providers")
        .and_then(serde_json::Value::as_object)
    else {
        return (0, 0);
    };
    let models = providers
        .values()
        .filter_map(|provider| provider.get("models").and_then(serde_json::Value::as_array))
        .map(|models| models.len())
        .sum();
    (models, providers.len())
}

/// What the engine can do right now.
#[tauri::command]
pub async fn engine_status() -> EngineStatus {
    // `async` for the same reason as `detect_runtime`: probing spawns a Node
    // process, and a sync command would stall the thread that drives the window.
    status()
}

/// The same answer, after looking at the machine again.
///
/// The discovery cache exists for speed, and it is what makes a runtime
/// installed while the app is running invisible; this drops it so "重新检测"
/// means what it says.
#[tauri::command]
pub async fn redetect_engine() -> EngineStatus {
    minds_runtime::invalidate();
    status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locked_range_is_readable() {
        let (minimum, maximum) = locked_range();
        assert!(!minimum.is_empty(), "runtime.lock must pin a minimum");
        assert!(!maximum.is_empty(), "runtime.lock must pin a maximum");
        assert_eq!(range_text("19.4.6", "19.4.6"), "19.4.6");
        assert_eq!(range_text("19.4.6", "19.4.7"), "19.4.6 – 19.4.7");
    }

    #[test]
    fn a_version_inside_the_range_is_ready() {
        assert!(version_in_range(Some("19.4.6"), "19.4.6", "19.4.6"));
        assert!(version_in_range(Some("19.4.7"), "19.4.6", "19.4.7"));
    }

    #[test]
    fn a_version_outside_the_range_is_a_mismatch() {
        assert!(!version_in_range(Some("19.4.5"), "19.4.6", "19.4.6"));
        assert!(!version_in_range(Some("20.0.0"), "19.4.6", "19.4.6"));
    }

    #[test]
    fn an_unknown_version_is_a_mismatch() {
        // A runtime that will not say what it is cannot be assumed to be the
        // one this build was tested against.
        assert!(!version_in_range(None, "19.4.6", "19.4.6"));
        assert!(!version_in_range(Some("unknown"), "19.4.6", "19.4.6"));
    }

    #[test]
    fn a_version_the_lock_cannot_express_is_not_judged() {
        // An unreadable lock must not turn every runtime into a mismatch; the
        // build-time gate is what keeps the lock honest.
        assert!(version_in_range(Some("19.4.6"), "", ""));
    }
}
