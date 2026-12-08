//! The glass overlay, opened on request.
//!
//! The shell asks for it once it is up: creating a second WebView2 while the
//! first one is still starting fails, and the overlay has nothing to gain from
//! racing it.

use tauri::AppHandle;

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
