//! The glass overlay: a transparent, frameless panel with real glass under it.
//!
//! The upstream crate stacks its surface *below* the host window, so the host
//! has to be transparent or the glass is simply never seen. The application
//! shell is an ordinary opaque window — it cannot be the glass host — so the
//! glass lives in its own small overlay that floats above the desktop, which
//! is also what the design language asks for: Liquid Glass belongs to the
//! navigation and interaction layer, not to the content area.
//!
//! The overlay is opened on request from the shell rather than during
//! startup: a second WebView2 created while the first one is still coming up
//! fails with `ERROR_INVALID_STATE`, and the overlay has no reason to race
//! the window it sits on top of.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// The window label. The renderer asks for it to know which shell it is.
pub const LABEL: &str = "glass";

/// The overlay's size, in logical pixels. The glass surface fills it.
const WIDTH: f64 = 560.0;
const HEIGHT: f64 = 420.0;

/// The browser arguments of the overlay window.
///
/// They have to be the same string the shell window uses in
/// `tauri.conf.json`: WebView2 gives webviews with different arguments
/// different browser environments, and each environment needs its own
/// registration of Tauri's custom protocol handler. A second environment
/// therefore has no handler, and the overlay would load a blank page.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// Open the glass overlay, or bring it back if it is already there.
///
/// The window and the surface beneath it are created together: the surface is
/// only useful under a transparent host, and the host is only useful with a
/// surface under it.
pub fn open(app: &AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(LABEL) {
        let _ = existing.show();
        if let Some(surfaces) = app.try_state::<crate::native_glass::Surfaces>() {
            surfaces.show_all();
        }
        let _ = existing.set_focus();
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Minds")
        .inner_size(WIDTH, HEIGHT)
        .position(center_x(app)?, center_y(app)?)
        // The upstream's design needs a transparent host: the glass surface is
        // stacked below it, and the desktop has to come through.
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // A layered window cannot have a DWM shadow, and the glass surface
        // supplies its own depth cue.
        .shadow(false)
        .resizable(false)
        // The browser arguments must be byte-identical to the shell window's
        // (see `tauri.conf.json`): WebView2 puts webviews with different
        // arguments into different browser environments, and Tauri registers
        // its custom protocol handler per environment. A second environment
        // therefore has no handler, and the overlay would load a blank page.
        //
        // The upstream crate asks for `--force-device-scale-factor=1`,
        // because it pushes rectangles in physical pixels. The surface fills
        // the host window's physical rect (`GetWindowRect`), so it stays
        // aligned with the DOM at any scale; only the corner radius is
        // expressed in surface pixels and is scaled to the window's DPI in
        // `native_glass`.
        .additional_browser_args(BROWSER_ARGS);

    let window = builder
        .build()
        .map_err(|error| format!("overlay window: {error}"))?;

    // The surface is created on the thread that owns the window.
    //
    // The upstream creates the surface as a window of its own and stacks it
    // under the host with `SetWindowPos(SWP_ASYNCWINDOWPOS)`: such a request
    // is posted to the *owning* thread's message queue and applied when that
    // thread pumps its messages. Created from a worker thread — which is
    // where an async command runs — that queue is never pumped, so the
    // stacking never happens and the surface stays on top of the panel it is
    // supposed to sit under: the panel simply disappears behind the glass.
    // `SetWindowSubclass` fails for the same reason.
    //
    // The main thread owns the window and pumps its queue, so the surface is
    // created there.
    let handle = app.clone();
    let owned = window.clone();
    window
        .run_on_main_thread(move || match crate::native_glass::enable(&owned) {
            Some(surface) => {
                handle.state::<crate::native_glass::Surfaces>().add(surface);
                crate::native_glass::watch(&handle, &owned);
                crate::logging::info(
                    "window",
                    &format!(
                        "material: {}",
                        crate::native_glass::Native::Enabled.as_str()
                    ),
                );
            }
            None => {
                crate::logging::info(
                    "window",
                    &format!(
                        "material: {}",
                        crate::native_glass::Native::Unavailable.as_str()
                    ),
                );
            }
        })
        .map_err(|error| format!("glass surface thread: {error}"))?;
    Ok(())
}

/// The overlay's left edge, centred on the primary monitor.
fn center_x(app: &AppHandle) -> Result<f64, String> {
    let Some(monitor) = app.primary_monitor().map_err(|error| error.to_string())? else {
        return Ok(120.0);
    };
    let scale = monitor.scale_factor();
    let size = monitor.size().to_logical::<f64>(scale);
    let position = monitor.position().to_logical::<f64>(scale);
    Ok((position.x + (size.width - WIDTH) / 2.0).round())
}

/// The overlay's top edge, centred on the primary monitor.
fn center_y(app: &AppHandle) -> Result<f64, String> {
    let Some(monitor) = app.primary_monitor().map_err(|error| error.to_string())? else {
        return Ok(120.0);
    };
    let scale = monitor.scale_factor();
    let size = monitor.size().to_logical::<f64>(scale);
    let position = monitor.position().to_logical::<f64>(scale);
    Ok((position.y + (size.height - HEIGHT) / 2.0).round())
}
