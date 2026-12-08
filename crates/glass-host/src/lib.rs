//! Win32 preparation for a window that carries the native glass surface.
//!
//! # Why this crate exists
//!
//! The upstream crate (`alphamerics/liquid-glass`) stacks its D3D11 surface
//! *below* the host window, so the host has to be a real glass host:
//!
//! - `WS_EX_LAYERED` — the host composites against the surface underneath it;
//! - `WDA_EXCLUDEFROMCAPTURE` — the glass captures the monitor, so the host
//!   has to be invisible to that capture, or the glass ends up refracting the
//!   very panel that sits on top of it.
//!
//! Both calls are raw Win32, and the `windows` crate exposes them as `unsafe`
//! functions with no safe wrapper. The workspace forbids `unsafe` in its own
//! crates, and that rule is right for everything else in here: domain logic
//! has no business touching raw pointers.
//!
//! Rather than relax the rule everywhere, the calls live here — one crate,
//! one file, three functions, every `unsafe` line visible in one place. The
//! rule stays `forbid` in every other crate.
//!
//! Windows-only by construction: on other platforms the crate is empty and
//! the app keeps its CSS glass.

#![cfg(target_os = "windows")]

/// Make the window one a glass surface can sit under.
///
/// `hwnd` is the raw window handle, which is what the upstream crate takes
/// too — it has no framework dependency.
///
/// `exclude_from_capture` decides whether the window is hidden from screen
/// captures. It normally is: the glass samples the monitor, so the panel
/// must not come back into its own backdrop. Turning it off makes the glass
/// visible to a screenshot — which is what the screenshot regression check
/// needs, at the price of the panel being sampled into the backdrop.
pub fn prepare(hwnd: isize, exclude_from_capture: bool) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, SetWindowDisplayAffinity, SetWindowLongW,
        WDA_EXCLUDEFROMCAPTURE, WS_EX_LAYERED,
    };

    let handle = HWND(hwnd as *mut _);
    unsafe {
        // Layered: the host blends against the surface below it. The
        // upstream asks for it and a transparent Tauri overlay has to be
        // layered for the compositor to blend it.
        let style = GetWindowLongW(handle, GWL_EXSTYLE) as u32;
        SetWindowLongW(handle, GWL_EXSTYLE, (style | WS_EX_LAYERED.0) as i32);

        // Excluded from capture: the glass samples the monitor, and the panel
        // must not come back into its own backdrop.
        if exclude_from_capture {
            SetWindowDisplayAffinity(handle, WDA_EXCLUDEFROMCAPTURE)
                .map_err(|error| format!("capture exclusion failed: {error}"))?;
        }
    }
    Ok(())
}

/// The window's scale factor: `1.0` at 96 DPI, `1.5` at 144 DPI.
///
/// The glass surface is sized in physical pixels while the DOM that sits on
/// it is sized in CSS pixels, so anything expressed in "surface pixels" —
/// the corner radius, for one — has to be multiplied by this before it is
/// handed to the upstream crate. Otherwise the radius is half of what the
/// design calls for on a scaled display.
pub fn scale_factor(hwnd: isize) -> f32 {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;

    let handle = HWND(hwnd as *mut _);
    let dpi = unsafe { GetDpiForWindow(handle) };
    if dpi == 0 {
        // A window that has not been realized yet reports 0; the default
        // desktop is the safe assumption.
        return 1.0;
    }
    dpi as f32 / 96.0
}
