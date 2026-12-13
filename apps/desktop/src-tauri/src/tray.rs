//! One native tray for the lifetime of the app. Only the main webview may
//! request a hide. Restore and exit are native actions, never IPC commands.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::{commands::glass, logging};

const TRAY: &str = "minds-main";
pub(crate) const SHOW: &str = "minds.tray.show";
pub(crate) const QUIT: &str = "minds.tray.quit";

#[derive(Default)]
pub(crate) struct TrayState {
    exiting: AtomicBool,
}

impl TrayState {
    fn available(&self, caller: &str) -> bool {
        caller == "main" && !self.exiting.load(Ordering::Relaxed)
    }
}

pub(crate) trait TrayHost {
    fn tray_state(&self) -> Option<&TrayState>;
    fn restore_main(&self);
    fn request_exit(&self, code: i32);
}

impl TrayHost for AppHandle {
    fn tray_state(&self) -> Option<&TrayState> {
        self.try_state::<TrayState>().map(|state| state.inner())
    }

    fn restore_main(&self) {
        glass::dismiss(self);
    }

    fn request_exit(&self, code: i32) {
        self.exit(code);
    }
}

/// Tauri broadcasts every menu event. Route only our own items, and ignore
/// delayed clicks once a native exit has been requested.
pub(crate) fn dispatch(app: &impl TrayHost, id: &str) {
    let Some(state) = app.tray_state() else {
        return;
    };
    match id {
        SHOW if !state.exiting.load(Ordering::Relaxed) => app.restore_main(),
        QUIT if !state.exiting.swap(true, Ordering::Relaxed) => app.request_exit(0),
        _ => {}
    }
}

pub fn install(app: &AppHandle) {
    let Some(icon) = app.default_window_icon() else {
        logging::warn("window", "tray: missing app icon");
        return;
    };
    #[cfg(target_os = "linux")]
    if !linux::indicator_available() {
        logging::warn("window", "tray: no system indicator");
        return;
    }
    let menu = MenuBuilder::new(app)
        .text(SHOW, "显示主窗口")
        .separator()
        .text(QUIT, "彻底退出 Minds")
        .build();
    // Tauri holds the tray in its resource table until the app exits.
    let tray = menu.and_then(|menu| {
        TrayIconBuilder::with_id(TRAY)
            .icon(icon.clone())
            .tooltip("Minds")
            .menu(&menu)
            .show_menu_on_left_click(!cfg!(windows))
            .on_menu_event(|app, event| dispatch(app, event.id().as_ref()))
            .on_tray_icon_event(|tray, event| {
                // A double-click also produces button-up events. Never toggle
                // visibility, or the second click could hide the window again.
                if cfg!(windows)
                    && matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    )
                {
                    dispatch(tray.app_handle(), SHOW);
                }
            })
            .build(app)
    });
    match tray {
        Ok(_) => {
            app.manage(TrayState::default());
        }
        Err(error) => logging::warn("window", &format!("tray unavailable: {error}")),
    }
}

fn main_tray(window: &WebviewWindow) -> Option<TrayIcon> {
    let app = window.app_handle();
    if !app.tray_state()?.available(window.label()) {
        return None;
    }
    app.tray_by_id(TRAY)
}

#[tauri::command]
pub fn tray_available(window: WebviewWindow) -> bool {
    main_tray(&window).is_some()
}

// On Windows the builder can succeed while Explorer is down. Updating the
// icon checks Shell_NotifyIcon's result even for icons in the overflow area,
// where rect() can return None until the user opens the overflow menu.
#[cfg(windows)]
fn can_restore(tray: &TrayIcon) -> bool {
    let Some(icon) = tray.app_handle().default_window_icon() else {
        return false;
    };
    tray.set_icon(Some(icon.clone())).is_ok()
}

#[cfg(target_os = "linux")]
fn can_restore(_: &TrayIcon) -> bool {
    linux::panel_available()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn can_restore(tray: &TrayIcon) -> bool {
    matches!(tray.rect(), Ok(Some(_)))
}

/// Recheck at the point of use. A stale availability response must never
/// leave the user without a way to bring the window back.
#[tauri::command]
pub fn hide_to_tray(window: WebviewWindow) -> Result<bool, &'static str> {
    let Some(tray) = main_tray(&window) else {
        return Ok(false);
    };
    if !can_restore(&tray) {
        return Ok(false);
    }
    window.hide().map_err(|error| {
        logging::warn("window", &format!("hide to tray: {error}"));
        "hide-failed"
    })?;
    glass::hide_overlay(window.app_handle());
    Ok(true)
}

#[cfg(target_os = "linux")]
mod linux {
    use dbus::blocking::{Connection, stdintf::org_freedesktop_dbus::Properties};

    pub(super) fn indicator_available() -> bool {
        // The GTK backend loads this optional library lazily and panics
        // when it is missing. Probe it before handing control to GTK.
        panel_available()
            && std::panic::catch_unwind(|| std::sync::LazyLock::force(&libappindicator_sys::LIB))
                .is_ok()
    }

    pub(super) fn panel_available() -> bool {
        const WATCHER: &str = "org.kde.StatusNotifierWatcher";
        let Ok(bus) = Connection::new_session() else {
            return false;
        };
        let watcher = bus.with_proxy(
            WATCHER,
            "/StatusNotifierWatcher",
            std::time::Duration::from_millis(250),
        );
        watcher
            .get::<bool>(WATCHER, "IsStatusNotifierHostRegistered")
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Restore,
        Exit(i32),
    }

    #[derive(Default)]
    struct Probe {
        tray: Option<TrayState>,
        calls: RefCell<Vec<Call>>,
    }

    impl Probe {
        fn with_tray() -> Self {
            Self {
                tray: Some(TrayState::default()),
                ..Self::default()
            }
        }
    }

    impl TrayHost for Probe {
        fn tray_state(&self) -> Option<&TrayState> {
            self.tray.as_ref()
        }

        fn restore_main(&self) {
            self.calls.borrow_mut().push(Call::Restore);
        }

        fn request_exit(&self, code: i32) {
            self.calls.borrow_mut().push(Call::Exit(code));
        }
    }

    #[test]
    fn dispatch_show_only_restores_even_on_repeated_clicks() {
        let app = Probe::with_tray();
        dispatch(&app, SHOW);
        dispatch(&app, SHOW);
        assert_eq!(*app.calls.borrow(), [Call::Restore, Call::Restore]);
        let state = app.tray_state().unwrap();
        assert!(state.available("main"));
        assert!(!state.available("glass"));
        assert!(!state.available("other"));
    }

    #[test]
    fn dispatch_quit_exits_once_with_success_and_blocks_late_actions() {
        let app = Probe::with_tray();
        dispatch(&app, QUIT);
        dispatch(&app, QUIT);
        dispatch(&app, SHOW);
        assert_eq!(*app.calls.borrow(), [Call::Exit(0)]);
        assert!(!app.tray_state().unwrap().available("main"));
    }

    #[test]
    fn dispatch_ignores_unrelated_menus_and_missing_trays() {
        let app = Probe::with_tray();
        dispatch(&app, "quit");
        assert!(app.calls.borrow().is_empty());
        let missing = Probe::default();
        dispatch(&missing, SHOW);
        dispatch(&missing, QUIT);
        assert!(missing.calls.borrow().is_empty());
    }

    #[test]
    fn renderers_cannot_remove_the_tray_or_exit_the_process() {
        for capability in [
            include_str!("../capabilities/default.json"),
            include_str!("../capabilities/glass.json"),
        ] {
            let acl: serde_json::Value = serde_json::from_str(capability).unwrap();
            for value in acl["permissions"].as_array().unwrap() {
                let permission = value.as_str().unwrap();
                assert!(!permission.starts_with("core:tray:"));
                assert!(!permission.starts_with("core:menu:"));
                assert!(!matches!(
                    permission,
                    "core:default" | "core:window:allow-hide" | "process:allow-exit"
                ));
            }
        }
    }
}
