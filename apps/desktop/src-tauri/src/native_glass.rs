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

#[cfg(target_os = "windows")]
use std::sync::Mutex;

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

/// Whether the user asked for the native surface at all.
///
/// The native path is opt-in until it has been validated on real hardware
/// (multi-monitor, DPI scaling, HDR): the CSS glass stays the shipped default
/// and the fallback wherever the native path is unavailable.
///
/// The tier is Windows-only, so the other platforms answer no whatever the
/// environment says.
pub fn requested() -> bool {
    if !cfg!(target_os = "windows") {
        return false;
    }
    // Off by default again (2026-12-09): the palette only opens while Minds
    // has focus, so the glass refracts Minds itself, not the wallpaper.
    // Kept as an opt-in backup: MINDS_NATIVE_GLASS=1.
    match std::env::var("MINDS_NATIVE_GLASS") {
        Ok(value) => !value.is_empty() && value != "0",
        Err(_) => false,
    }
}

/// Whether the glass may show up in a screen capture.
///
/// The host window and the glass surface are excluded from captures by
/// default: the glass samples the monitor, and a window that is part of its
/// own backdrop refracts itself. The price is that a screenshot of the glass
/// shows nothing — so the screenshot regression check turns the exclusion
/// off, and accepts the self-sampling it causes.
#[cfg(target_os = "windows")]
pub fn capturable() -> bool {
    flag("MINDS_GLASS_CAPTURABLE")
}

/// Whether an environment flag is set to something other than "0".
#[cfg(target_os = "windows")]
fn flag(name: &str) -> bool {
    match std::env::var(name) {
        Ok(value) => !value.is_empty() && value != "0",
        Err(_) => false,
    }
}

/// Every glass surface in this app.
///
/// More than one window can carry glass (the overlay today, the shell window
/// tomorrow), and the upstream surface is `Send` but not `Sync` because it
/// owns a D3D11 device — so the registry holds them behind a mutex and only
/// ever locks it for the short calls below.
pub struct Surfaces {
    #[cfg(target_os = "windows")]
    inner: Mutex<Vec<Surface>>,
}

impl Surfaces {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "windows")]
            inner: Mutex::new(Vec::new()),
        }
    }

    /// Keep a surface for as long as the app runs.
    #[cfg(target_os = "windows")]
    pub fn add(&self, surface: Surface) {
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.push(surface);
    }

    /// Keep a surface for as long as the app runs.
    ///
    /// The other platforms have no surface to keep; the call site is the same
    /// everywhere so that the overlay does not need a platform branch.
    #[cfg(not(target_os = "windows"))]
    pub fn add(&self, _surface: Surface) {}

    /// Hide every surface and stop rendering (the overlay was dismissed).
    /// Without this the D3D11 surface window stays on screen after its
    /// WebView host hides, which reads as "the glass did not close".
    pub fn hide_all(&self) {
        #[cfg(target_os = "windows")]
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for surface in guard.iter() {
                surface.set_hidden(true);
            }
        }
    }

    /// Resume rendering and re-show every surface under its host.
    pub fn show_all(&self) {
        #[cfg(target_os = "windows")]
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for surface in guard.iter() {
                surface.set_hidden(false);
            }
        }
    }

    /// Re-align every surface with its host window.
    pub fn sync_all(&self) {
        #[cfg(target_os = "windows")]
        {
            let guard = match self.inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for surface in guard.iter() {
                surface.sync();
            }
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
    inner: Mutex<liquid_glass::GlassSurface>,
    host: isize,
}

/// The glass surface, kept alive for as long as the window is.
///
/// The other platforms have no native surface; the type exists so the call
/// site does not need a platform branch.
#[cfg(not(target_os = "windows"))]
pub struct Surface;

#[cfg(target_os = "windows")]
impl Surface {
    /// Hide (pause + hide window) or show (resume + re-anchor, which shows it).
    pub fn set_hidden(&self, hidden: bool) {
        {
            let mut inner = match self.inner.lock() {
                Ok(inner) => inner,
                Err(poisoned) => poisoned.into_inner(),
            };
            inner.set_paused(hidden);
            if hidden {
                let _ = inner.hide_window();
                return;
            }
        }
        self.sync();
    }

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
/// The window has to be a *glass host*: transparent, frameless and excluded
/// from screen capture. A surface stacked under an ordinary opaque window is
/// simply invisible, which is why the glass lives in its own overlay window
/// rather than in the application shell.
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

    let capturable = capturable();
    // The polarity matters: the host is excluded from captures by default,
    // because the glass samples the monitor and a host that comes back into
    // its own backdrop refracts itself. `MINDS_GLASS_CAPTURABLE=1` is the
    // other way round — the host stays in the capture, which is what the
    // screenshot regression needs.
    prepare_host(hwnd, !capturable);
    // The corner radius is a design value in CSS pixels, while the surface
    // works in physical pixels — on a scaled display the radius has to follow
    // the window, or the glass rounds less than the panel above it.
    let scale = minds_glass_host::scale_factor(hwnd);
    let config = liquid_glass::GlassConfig {
        // The panel's own corner radius, in surface pixels. The CSS side is
        // `--radius-3xl` (20px) — `packages/ui/src/styles/theme.css` — and the
        // two have to agree, or the glass rounds differently than the panel
        // it sits under.
        corner_radius_px: 20.0 * scale,
        // The upstream's borderless helper: tao keeps WS_CAPTION in the
        // overlay's style, so the classic frame repaints on every focus
        // change unless the host is restyled.
        style_host_window: true,
        // Global: the backdrop is the captured monitor, so the desktop really
        // comes through the panel instead of the app's own pixels.
        backdrop_source: liquid_glass::BackdropSource::Global,
        // BeneathHost: the surface is the desktop seen through the panel.
        placement: liquid_glass::SurfacePlacement::BeneathHost,
        // The surface must not capture itself.
        exclude_from_capture: !capturable,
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
        inner: Mutex::new(surface),
        host: hwnd,
    };
    let params = reference_material();
    {
        let mut inner = match surface.inner.lock() {
            Ok(inner) => inner,
            Err(poisoned) => poisoned.into_inner(),
        };
        // The keeping-corner variant: a plain `set_shader_params` would
        // replace the whole parameter block, and the default block carries
        // `capsule_radius: 0.5` — a full capsule. The surface would then draw
        // a stadium instead of the panel's rounded rectangle, and the glass
        // would cut across the panel's own corners.
        if let Err(error) = inner.set_shader_params_keeping_corner(params) {
            crate::logging::warn("window", &format!("glass: params not applied: {error}"));
        }
    }
    surface.sync();
    Some(surface)
}

/// The Liquid material tuned to docs/design/liquid-glass.md §1 (QuotaView
/// reference): a near-black panel that stays readable in the centre while the
/// wallpaper comes through, re-saturated, with a lit rim from the upper left,
/// a contact shadow on the far bevel, and a soft rim refraction with slight
/// dispersion. Only upstream `GlassShaderParams` fields are used; everything
/// unnamed keeps the upstream default.
#[cfg(target_os = "windows")]
fn reference_material() -> liquid_glass::GlassShaderParams {
    liquid_glass::GlassShaderParams {
        // Rim refraction: visible bend at the edge, not a fisheye.
        refraction_strength: 22.0,
        edge_band: 0.22,
        chromatic_offset_texels: 1.1,
        chromatic_blend: 0.55,
        // Deep, clean blur so text on top stays legible (reference §1.1).
        blur_radius_texels: 10.0,
        blur_samples: 4.0,
        // Dark glass: the tint carries the panel, vibrancy lets bright
        // wallpaper pull more tint and dark wallpaper stay clear, and the
        // backdrop keeps its own colour (the reference's violet light).
        glass_tint: [0.04, 0.04, 0.06],
        tint_strength: 0.62,
        vibrancy: 0.7,
        vibrancy_saturation: 0.45,
        // Specular rim: lit from the upper left, faint mirrored glint,
        // polished, plus the inner contact shadow that makes it a ridge.
        outline_strength: 1.35,
        outline_angle_degrees: 225.0,
        outline_mirror: 0.35,
        outline_thickness_px: 3.0,
        outline_falloff: 1.6,
        rim_shadow_strength: 0.5,
        border_thickness_px: 1.0,
        border_opacity: 0.35,
        // Opening dissolves instead of the bubble reveal: a tool panel, not
        // a toy.
        glass_fade: 1.0,
        ..Default::default()
    }
}

/// Every other platform keeps the CSS glass; there is no native tier here.
#[cfg(not(target_os = "windows"))]
pub fn enable(_window: &tauri::WebviewWindow) -> Option<Surface> {
    None
}

/// Make the host window one a glass surface can sit under.
///
/// Two Win32 details the upstream crate's README spells out and that nothing
/// else does for us:
///
/// - `WS_EX_LAYERED`: the host is a transparent overlay, and the compositor
///   has to know it blends against the surface underneath it;
/// - `WDA_EXCLUDEFROMCAPTURE`: the glass captures the monitor, so without
///   this the overlay's own pixels come back into the capture and the glass
///   ends up refracting itself.
///
/// Both calls live in `minds-glass-host`: they are raw Win32 with no safe
/// wrapper, and the workspace keeps `unsafe` out of every other crate.
#[cfg(target_os = "windows")]
fn prepare_host(hwnd: isize, exclude_from_capture: bool) {
    if let Err(error) = minds_glass_host::prepare(hwnd, exclude_from_capture) {
        crate::logging::warn("window", &format!("glass: host not prepared: {error}"));
    }
}

/// Keep the surfaces aligned with their host windows.
///
/// The glass lives in its own window stacked under the app's, so a move or a
/// resize leaves it behind until someone tells it where the host went.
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
        if let Some(surfaces) = handle.try_state::<Surfaces>() {
            surfaces.sync_all();
        }
    });
}
