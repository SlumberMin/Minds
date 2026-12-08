//! The native liquid-glass surface — the only tier that can actually
//! refract, disperse and let the desktop through.
//!
//! CSS `backdrop-filter` blurs what is inside the app; Windows Mica tints the
//! wallpaper; neither can bend light at an edge. The upstream crate can: it
//! captures the monitor with Windows Graphics Capture and composites the
//! pixels through a D3D11 shader (refraction, dual-Kawase blur, chromatic
//! dispersion). See `docs/process/adr/0011-native-liquid-glass-surface.md`.
//!
//! Everything here is best-effort and Windows-only. When the surface cannot be
//! created — no capture permission, an older Windows, a machine without a
//! usable GPU path — the app keeps the CSS glass and says so in the log. The
//! user is never blocked by a missing material.

/// What the native surface ended up being, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Native {
    /// A real D3D11 glass surface under the window.
    Enabled,
    /// Not Windows, or the surface could not be created.
    Unavailable,
}

impl Native {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "liquid glass (native)",
            Self::Unavailable => "not available",
        }
    }
}

/// The glass surface, kept alive for as long as the window is.
///
/// Dropping the surface stops the capture and destroys the surface window, so
/// this type exists mainly to own it.
#[cfg(target_os = "windows")]
pub struct Surface {
    // The upstream surface is `Send` but not `Sync`: it owns a D3D11 device.
    // The mutex is what makes it shareable, and it is only ever locked for the
    // short calls below.
    inner: std::sync::Mutex<liquid_glass::GlassSurface>,
    host: isize,
}

#[cfg(target_os = "windows")]
impl Surface {
    /// Re-align the surface with the host window.
    ///
    /// The surface is a separate DWM window stacked under the host, so any
    /// move or resize leaves it in the wrong place until it is told.
    pub fn sync(&self) {
        let mut inner = match self.inner.lock() {
            Ok(inner) => inner,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Err(error) = inner.sync_bounds(self.host) {
            crate::logging::warn("window", &format!("glass sync failed: {error}"));
        }
    }
}

/// Start the native surface for this window.
///
/// `GlassConfig` is the creation-time shape of the glass; the shader params
/// that follow are the material itself. The values here are the middle of the
/// road: enough refraction to read as glass, enough dispersion to notice at
/// the edge, not enough to look like a prism.
#[cfg(target_os = "windows")]
pub fn enable(window: &tauri::WebviewWindow) -> Option<Surface> {
    let hwnd = match window.hwnd() {
        Ok(handle) => handle.0 as isize,
        Err(error) => {
            crate::logging::warn("window", &format!("glass: no hwnd: {error}"));
            return None;
        }
    };

    // tao keeps WS_CAPTION in the style, so the classic frame repaints on
    // focus changes; the subclass suppresses them.
    if let Err(error) = liquid_glass::install_activation_subclass(hwnd) {
        crate::logging::warn(
            "window",
            &format!("glass: activation subclass failed: {error}"),
        );
    }

    let config = liquid_glass::GlassConfig {
        corner_radius_px: 18.0,
        style_host_window: true,
        ..Default::default()
    };

    let surface = match liquid_glass::GlassSurface::create(hwnd, config) {
        Ok(surface) => surface,
        Err(error) => {
            crate::logging::warn("window", &format!("glass: surface not created: {error}"));
            return None;
        }
    };

    let surface = Surface {
        inner: std::sync::Mutex::new(surface),
        host: hwnd,
    };
    let params = liquid_glass::GlassShaderParams {
        refraction_strength: 14.0,
        chromatic_offset_texels: 1.2,
        chromatic_blend: 0.35,
        tint_strength: 0.08,
        blur_radius_texels: 3.0,
        ..Default::default()
    };
    {
        let mut inner = match surface.inner.lock() {
            Ok(inner) => inner,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Err(error) = inner.set_shader_params(params) {
            crate::logging::warn("window", &format!("glass: params not applied: {error}"));
        }
    }
    surface.sync();
    Some(surface)
}

/// Every other platform keeps the CSS glass; there is no native tier here.
#[cfg(not(target_os = "windows"))]
pub fn enable(_window: &tauri::WebviewWindow) -> Option<()> {
    None
}

/// Keep the surface aligned with the host window.
///
/// The glass lives in its own window stacked under the app, so a move or a
/// resize leaves it behind until someone tells it where the host went.
#[cfg(target_os = "windows")]
pub fn watch(app: &tauri::AppHandle, window: &tauri::WebviewWindow) {
    use tauri::Manager;

    let handle = app.clone();
    window.on_window_event(move |event| {
        if !matches!(
            event,
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
        ) {
            return;
        }
        if let Some(surface) = handle.try_state::<Surface>() {
            surface.sync();
        }
    });
}

/// No surface to align on other platforms.
#[cfg(not(target_os = "windows"))]
pub fn watch(_app: &tauri::AppHandle, _window: &tauri::WebviewWindow) {}
