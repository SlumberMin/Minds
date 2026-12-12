//! Minds desktop shell — thin assembly only.
//!
//! Domain logic lives in the `crates/*` workspace members (see
//! `docs/architecture/README.md`); this crate wires them to Tauri: windows,
//! commands, events. Commands live in `commands/` and must stay this small.

// Tauri and its platform crates legitimately pull in more than one major
// version of several dependencies (windows-*, syn, thiserror, jiff). Those are
// upstream choices, not something this shell can resolve locally; treating
// them as errors would keep the whole crate out of the Rust gate.
#![allow(clippy::multiple_crate_versions)]

mod approval;
mod capability_inject;
mod commands;
mod context_inject;
mod evidence_observer;
mod glass_overlay;
mod logging;
mod material;
mod memory_approval;
mod native_glass;
mod policy_inject;
mod policy_registry;
mod repo_map_cache;
mod session;
mod session_watcher;
mod settings;
mod tool_approval;
mod tool_system;
mod trace_observer;
mod warm_runtime;

use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default();
    // Issue #9: the window draws its own title area; this keeps the Win11 Snap
    // Layout flyout on the custom maximize button (third-party, see notices).
    #[cfg(windows)]
    let builder = builder.plugin(
        tauri_plugin_snap_layout::init()
            .button_id("window-maximize")
            .build(),
    );
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() != tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        return;
                    }
                    // The handler runs on the main thread, and creating a
                    // WebView2 from there while the main thread waits for it
                    // deadlocks — the same reason `open_glass_overlay` is
                    // async. Hand the work to the async runtime.
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        commands::glass::toggle(handle).await;
                    });
                })
                .build(),
        )
        .setup(|app| {
            // Start logging before anything else, so a failure during startup is
            // in the file rather than only on a screen nobody can read later.
            capability_inject::init(app.handle());
            if let Ok(directory) = app.path().app_data_dir() {
                logging::init(&directory);
            }
            logging::info(
                "app",
                &format!(
                    "OMP {}",
                    minds_runtime::locate()
                        .map(|info| {
                            let version = info
                                .version
                                .map(|version| format!(" v{version}"))
                                .unwrap_or_default();
                            format!("{}{version}", info.path.display())
                        })
                        .unwrap_or_else(|| "not found".to_string())
                ),
            );

            // Window material, where the OS has one. Best-effort: the design's
            // level B/C fallbacks are pure CSS and take over silently.
            if let Some(window) = app.get_webview_window("main") {
                let info = material::remember(material::apply(&window));
                logging::info("window", &format!("material: {}", info.level));
            }

            // The native liquid-glass surface: real refraction, real dispersion,
            // the desktop visible through the panel.
            //
            // It lives in its own transparent overlay, not in the shell: the
            // upstream surface stacks *below* its host, so an opaque host
            // hides the glass completely. The shell is an ordinary application
            // window; the overlay is the interaction layer the design language
            // asks for.
            //
            // The overlay itself is opened by the renderer once the shell is
            // up (see `commands::glass`), because a second WebView2 created
            // during startup fails while the first one is still coming up.
            //
            // Opt-in while it is validated on real hardware (multi-monitor,
            // DPI scaling, HDR): the CSS glass stays the shipped default and
            // the fallback wherever the native path is unavailable.
            app.manage(native_glass::Surfaces::new());

            // The overlay's own hotkey. Registered only when the overlay can
            // actually open: a global shortcut is a claim on a key the whole
            // system shares, and taking Ctrl+Alt+K from every other app to
            // open a panel that is switched off would be theft.
            if native_glass::requested() {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                match app.handle().global_shortcut().register("Ctrl+Alt+K") {
                    Ok(()) => logging::info("window", "glass: hotkey Ctrl+Alt+K"),
                    Err(error) => {
                        logging::warn("window", &format!("glass: hotkey not registered: {error}"))
                    }
                }
            }

            // Point discovery at a runtime this app downloaded on a previous run,
            // before anything asks for one. Done here rather than in `locate`
            // because the location is Tauri's to know.
            if let Ok(base) = app.path().app_data_dir() {
                let downloaded = latest_downloaded_runtime(&base);
                if let Some(path) = downloaded.as_ref() {
                    logging::info("runtime", &format!("downloaded: {}", path.display()));
                }
                // Set before the warm-up thread below reads it, and before any
                // session exists.
                minds_runtime::set_downloaded_runtime(downloaded);
            }

            // Warm discovery now that the downloaded-runtime preference is
            // set: the probe spawns `omp --version` (~0.6s of Node boot), and
            // doing it on a side thread keeps that latency off the path the
            // renderer waits on when it opens a conversation.
            std::thread::Builder::new()
                .name("omp-warmup".into())
                .spawn(|| {
                    let _ = minds_runtime::locate();
                })
                .ok();

            // The approval policy is read before anything can start a runtime, so
            // neither a review nor a launch runs against defaults the user did
            // not choose.
            let policy_directory = app.path().app_config_dir().ok();
            let policy = approval::ApprovalPolicyState::load(policy_directory);
            let mode = commands::session::open::launch_mode(policy.get().mode);
            app.manage(policy);

            // Start a runtime now, so the first session opens without waiting for
            // Node to boot. The process is launched session-less and moved onto
            // whichever session the user opens first.
            // Every tool call, agent or manual, is audited by the gateway (S3).
            if let Ok(directory) = app.path().app_data_dir()
                && let Ok(state) = app
                    .state::<std::sync::Mutex<tool_system::MtsState>>()
                    .lock()
            {
                state.gateway.0.set_audit_path(directory.join("audit.db"));
            }
            // `Ask` decisions on agent tool calls become approval cards (S4).
            let approver = tool_approval::HostToolApprover::new(
                app.state::<session::SessionManager>().inner().clone(),
            );
            if let Ok(state) = app
                .state::<std::sync::Mutex<tool_system::MtsState>>()
                .lock()
            {
                state
                    .gateway
                    .0
                    .set_approver(std::sync::Arc::new(approver.clone()));
            }
            app.manage(approver);
            let gateway = app
                .state::<std::sync::Mutex<tool_system::MtsState>>()
                .lock()
                .map(|state| state.gateway.clone())
                .unwrap_or_else(|_| minds_host_tools::standalone_gateway());
            app.manage(commands::session::open::warm_omp(mode, gateway));

            // Warm the settings cache in the background: the probe costs ~750 ms
            // (it boots Node), and the settings page must open instantly. This
            // is the full `warm_settings` path — schema written to disk and the
            // in-memory cache filled — not a bare `settings::list` whose result
            // would be thrown away, which is what made the first settings visit
            // pay the whole cost anyway.
            let warm_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = commands::settings::warm_settings(warm_handle).await;
            });

            // Reopen the folders from the previous run. Restoring before the
            // first `list_workspaces` is what makes the workspace view show
            // something instead of asking for a directory again.
            let directory = app.path().app_config_dir().ok();
            let saved = directory
                .as_deref()
                .map(settings::ShellSettings::load)
                .unwrap_or_default();
            let registry = app.state::<std::sync::Mutex<minds_workspace::WorkspaceRegistry>>();
            if let Ok(mut registry) = registry.lock() {
                registry.restore(&saved.workspace_roots());
            }

            // Watch the session directory. The runtime writes those files, not
            // the app, so without this the list only changes when the user
            // asks for it. The watcher only says "something changed"; the
            // index decides what that means.
            let emit_handle = app.handle().clone();
            match session_watcher::SessionWatcher::start(
                minds_runtime_omp::default_sessions_root(),
                move || {
                    use tauri::Emitter;
                    let _ = emit_handle.emit(session_watcher::SESSIONS_CHANGED, ());
                },
            ) {
                Some(watcher) => {
                    app.manage(watcher);
                }
                None => {
                    logging::info("session", "watcher: not available (list refreshes by hand)");
                }
            }
            Ok(())
        })
        .manage(policy_registry::PolicyRegistry::default())
        .manage(memory_approval::MemoryApprovals::default())
        .manage(session::SessionManager::new())
        .manage(approval::PendingApprovals::new())
        // One index for every command: its cache is keyed by file size and mtime,
        // so a shared instance turns a full re-read into a stat per session.
        .manage(session::SessionIndexState::new())
        .manage(std::sync::Mutex::new(Vec::<
            minds_runtime_omp::settings::SettingEntry,
        >::new()))
        .manage(std::sync::Mutex::new(
            minds_workspace::WorkspaceRegistry::new(),
        ))
        .manage(std::sync::Mutex::new(
            minds_terminal::TerminalRegistry::new(),
        ))
        .manage(std::sync::Mutex::new(tool_system::build()))
        .invoke_handler(tauri::generate_handler![
            commands::runtime::detect_runtime,
            commands::runtime::diagnostics_path,
            commands::runtime::log_from_renderer,
            commands::runtime::window_material,
            commands::runtime::diagnostics_report,
            commands::runtime::save_diagnostics,
            commands::approval::approval_policy,
            commands::approval::set_approval_policy,
            commands::approval::reset_approval_presets,
            commands::approval::review_approval,
            commands::runtime_download::download_runtime,
            commands::runtime_download::downloaded_runtime_path,
            commands::runtime_download::pinned_runtime_version,
            commands::engine::engine_status,
            commands::engine::redetect_engine,
            commands::checks::list_project_checks,
            commands::checks::run_project_check,
            commands::checks::get_repo_map,
            commands::memory::list_memories,
            commands::memory::search_memories,
            commands::memory::upsert_memory,
            commands::memory::memory_session_override_enabled,
            commands::memory::memory_set_session_override,
            commands::capability::capability_list,
            commands::capability::capability_install,
            commands::capability::capability_set_enabled,
            commands::capability::capability_verify,
            commands::providers::add_custom_provider,
            commands::glass::open_glass_overlay,
            commands::glass::glass_overlay_available,
            commands::glass::dismiss_glass_overlay,
            commands::session::open::list_runtimes,
            commands::session::open::open_session,
            commands::session::submit_command,
            commands::session::session_stats,
            commands::session::check_session_lease,
            commands::session::login_providers,
            commands::session::ack_batch,
            commands::session::close_session,
            commands::session::delete_session,
            commands::session::list_open_sessions,
            commands::session::session_snapshot,
            commands::session::replay_session_batches,
            commands::session::list_sessions,
            commands::session::read_session_history,
            commands::session::session_tree,
            commands::session::navigate_tree,
            commands::session::fork_session,
            commands::session::rename_session,
            commands::session::search_sessions,
            commands::workspace::add_workspace,
            commands::workspace::list_workspaces,
            commands::workspace::locate_path,
            commands::workspace::list_workspace_dir,
            commands::workspace::read_workspace_file,
            commands::workspace::write_workspace_file,
            commands::workspace::list_checkpoints,
            commands::workspace::restore_checkpoint,
            commands::git::git_status,
            commands::git::git_worktrees,
            commands::git::git_diff,
            commands::git::git_stage,
            commands::git::git_unstage,
            commands::git::git_commit,
            commands::git::git_discard,
            commands::git::git_branches,
            commands::git::git_switch_branch,
            commands::settings::settings_snapshot,
            commands::settings::models_snapshot,
            commands::settings::warm_settings,
            commands::settings::set_setting,
            commands::settings::cache_settings,
            commands::settings::list_models,
            commands::settings::switch_model,
            commands::settings::set_thinking_level,
            commands::settings::begin_login,
            commands::mcp::mcp_snapshot,
            commands::mcp::mcp_upsert_server,
            commands::mcp::mcp_remove_server,
            commands::mcp::mcp_set_enabled,
            commands::skills::skills_snapshot,
            commands::skills::skills_set_ignored,
            commands::agents::agents_snapshot,
            commands::agents::agents_set_disabled,
            commands::personality::personality_snapshot,
            commands::personality::personality_save,
            commands::terminal::open_terminal,
            commands::terminal::write_terminal,
            commands::terminal::resize_terminal,
            commands::terminal::close_terminal,
            commands::trace::list_traces,
            commands::trace::load_trace,
            commands::trace::trace_reliability,
            commands::tools::list_tools,
            commands::tools::get_tool,
            commands::tools::search_tools,
            commands::tools::list_tool_executions,
            commands::tools::list_tool_permissions,
            commands::tools::set_tool_permission,
            commands::tools::execute_tool,
            commands::tools::discover_mcp_tools,
            commands::tools::list_recipes,
            commands::tools::execute_recipe,
            commands::tools::reload_tools,
            commands::tools::generate_tool_documentation,
            commands::tools::generate_all_documentation,
            commands::tools::export_tool_bundle,
            commands::tools::import_tool_bundle,
            commands::tools::get_tool_dependency_graph
        ])
        .run(tauri::generate_context!())
        .expect("Minds failed to start");
}

/// The newest runtime this app downloaded, if any.
///
/// Newest rather than fixed: a user who downloaded 19.4.6 then 19.4.8 should get
/// the latter, and the directory name is the version.
fn latest_downloaded_runtime(base: &std::path::Path) -> Option<std::path::PathBuf> {
    let runtimes = base.join("runtimes");
    let mut candidates: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&runtimes)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let directory = entry.path();
            if !directory.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let binary = find_binary(&directory)?;
            Some((name, binary))
        })
        .collect();
    // Version strings sort lexicographically only for single-digit components, so
    // compare numerically and fall back to the name.
    candidates.sort_by(|left, right| compare_versions(&left.0, &right.0));
    candidates.pop().map(|(_, path)| path)
}

/// The runtime binary inside a download directory.
fn find_binary(directory: &std::path::Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(directory).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("omp") && (name.ends_with(".exe") || !name.contains('.')) {
            return Some(path);
        }
    }
    None
}

/// Compare `MAJOR.MINOR.PATCH` strings; unparsable parts compare as zero.
fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parse = |value: &str| -> Vec<u64> {
        value
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let left_parts = parse(left);
    let right_parts = parse(right);
    for index in 0..left_parts.len().max(right_parts.len()) {
        let a = left_parts.get(index).copied().unwrap_or(0);
        let b = right_parts.get(index).copied().unwrap_or(0);
        match a.cmp(&b) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}
