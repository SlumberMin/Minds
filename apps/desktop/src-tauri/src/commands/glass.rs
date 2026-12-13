//! The glass overlay, opened on request.
//!
//! The shell asks for it once it is up: creating a second WebView2 while the
//! first one is still starting fails, and the overlay has nothing to gain from
//! racing it.

use tauri::{AppHandle, Manager};

/// Whether the overlay can be opened on this run.
///
/// Asked once at startup so the palette can say *why* the command is greyed
/// out instead of offering a button that silently does nothing.
#[tauri::command]
pub fn glass_overlay_available() -> bool {
    crate::native_glass::requested()
}

/// Open the glass overlay if the native tier is enabled.
///
/// Async on purpose. A synchronous Tauri command runs on the main thread,
/// and creating a WebView2 from the main thread while the main thread waits
/// for it is a deadlock — the window handle appears and the webview never
/// does. An async command runs on the async runtime, which leaves the event
/// loop free to finish the window.
///
/// Returns whether the overlay is there. The command is a no-op when the
/// native surface is not requested — the CSS glass stays the shipped
/// default — so the renderer can call it unconditionally.
#[tauri::command]
pub async fn open_glass_overlay(app: AppHandle) -> Result<bool, String> {
    if !crate::native_glass::requested() {
        crate::logging::info("window", "glass: not requested (the CSS glass carries it)");
        return Ok(false);
    }
    crate::logging::info("window", "glass: opening the overlay");
    match crate::glass_overlay::open(&app) {
        Ok(()) => Ok(true),
        Err(error) => {
            crate::logging::warn("window", &format!("glass overlay: {error}"));
            Err(error)
        }
    }
}

/// Hide the overlay and hand the desktop back to the shell window.
///
/// Picking a conversation in the overlay is only half an action: the user
/// asked to *go* somewhere, so the shell has to come forward with it.
///
/// Synchronous on purpose. Window calls are cheap and must not race: an async
/// command would let a second intent (a rapid Enter, then Esc) interleave and
/// leave the overlay visible behind the shell it just activated.
#[tauri::command]
pub fn dismiss_glass_overlay(app: AppHandle) {
    dismiss(&app);
}

/// What `dismiss_glass_overlay` does, for the hotkey to call directly.
pub fn dismiss(app: &AppHandle) {
    hide_overlay(app);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// Hiding to the tray also hides the floating panel, without activating main.
pub(crate) fn hide_overlay(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(crate::glass_overlay::LABEL) {
        let _ = window.hide();
    }
    if let Some(surfaces) = app.try_state::<crate::native_glass::Surfaces>() {
        surfaces.hide_all();
    }
}

/// Open the overlay, or hide it when it is already up.
///
/// The global hotkey's behaviour: one key that brings the panel in and takes
/// it away again, so the same shortcut that opened it can close it.
pub async fn toggle(app: AppHandle) {
    if let Some(window) = app.get_webview_window(crate::glass_overlay::LABEL)
        && window.is_visible().unwrap_or(false)
    {
        dismiss(&app);
        return;
    }
    if let Err(error) = open_glass_overlay(app).await {
        crate::logging::warn("window", &format!("glass hotkey: {error}"));
    }
}
