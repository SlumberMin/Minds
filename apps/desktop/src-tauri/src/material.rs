//! Window-level material, when the OS has one to offer.
//!
//! The design doc's degradation ladder has four levels; this module is only
//! level A. Levels B (CSS `backdrop-filter`) and C (solid surfaces) are in
//! `packages/ui/src/styles/glass.css` and apply themselves through `@supports`
//! and `prefers-reduced-transparency`.
//!
//! Every call here is best-effort on purpose: a material that fails to apply is
//! a slightly flatter window, and the app must not fail to start over one. That
//! is also why nothing is reported to the user — there is nothing for them to do.

/// What this window ended up with, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Windows 11 Mica: the desktop wallpaper tints the window backdrop.
    #[cfg(any(test, target_os = "windows"))]
    Mica,
    /// Windows 10/11 Acrylic: a blurred backdrop that works with other windows.
    #[cfg(any(test, target_os = "windows"))]
    Acrylic,
    /// macOS vibrancy.
    #[cfg(any(test, target_os = "macos"))]
    Vibrancy,
    /// No window material; the CSS glass is all that renders.
    None,
}

impl Applied {
    pub fn as_str(self) -> &'static str {
        match self {
            #[cfg(any(test, target_os = "windows"))]
            Self::Mica => "mica",
            #[cfg(any(test, target_os = "windows"))]
            Self::Acrylic => "acrylic",
            #[cfg(any(test, target_os = "macos"))]
            Self::Vibrancy => "vibrancy",
            Self::None => "none (css glass only)",
        }
    }
}

/// Apply the best material this OS offers, or report that there is none.
///
/// The order matters: Mica is the modern Windows 11 material and does not blur
/// other windows; Acrylic is the fallback that also works on Windows 10. Trying
/// Mica first and falling through keeps one code path per platform instead of a
/// version check that would need updating with each Windows release.
/// Whether a level-A material was applied, for the renderer to mark `<html>`.
///
/// The renderer needs to know because the body must only be transparent when
/// something is behind it; the shell cannot set a CSS class from Rust, so it
/// exposes the answer and the renderer applies it.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialInfo {
    pub level: String,
    /// True only for a real OS material, not the CSS fallback.
    pub native: bool,
}

#[cfg(target_os = "windows")]
pub fn apply(window: &tauri::WebviewWindow) -> Applied {
    use window_vibrancy::{apply_acrylic, apply_mica};

    if apply_mica(window, None).is_ok() {
        return Applied::Mica;
    }
    // A dark tint reads as part of the window rather than a grey haze over it.
    if apply_acrylic(window, Some((18, 18, 18, 125))).is_ok() {
        return Applied::Acrylic;
    }
    Applied::None
}

#[cfg(target_os = "macos")]
pub fn apply(window: &tauri::WebviewWindow) -> Applied {
    use window_vibrancy::{NSVisualEffectMaterial, NSVisualEffectState, apply_vibrancy};

    let applied = apply_vibrancy(
        window,
        NSVisualEffectMaterial::Sidebar,
        Some(NSVisualEffectState::Active),
        None,
    );
    if applied.is_ok() {
        Applied::Vibrancy
    } else {
        Applied::None
    }
}

/// Linux has no portable window material; the CSS glass is the whole story.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn apply(_window: &tauri::WebviewWindow) -> Applied {
    Applied::None
}

/// What the window got at startup, remembered for later queries.
static APPLIED: std::sync::Mutex<Option<Applied>> = std::sync::Mutex::new(None);

/// Record the startup decision and return it.
pub fn remember(applied: Applied) -> MaterialInfo {
    if let Ok(mut slot) = APPLIED.lock() {
        *slot = Some(applied);
    }
    info(applied)
}

/// The recorded decision, or `None` before startup finished.
pub fn current() -> Option<MaterialInfo> {
    APPLIED.lock().ok().and_then(|slot| slot.map(info))
}

/// Report what the window got, so the renderer can decide whether the body may
/// be transparent.
pub fn info(applied: Applied) -> MaterialInfo {
    MaterialInfo {
        level: applied.as_str().to_string(),
        native: applied != Applied::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_has_a_readable_name() {
        for level in [
            Applied::Mica,
            Applied::Acrylic,
            Applied::Vibrancy,
            Applied::None,
        ] {
            assert!(!level.as_str().is_empty());
        }
        // The fallback says what is actually happening, so a log line is honest
        // about it rather than looking like a material was applied.
        assert!(Applied::None.as_str().contains("css glass only"));
    }
}
