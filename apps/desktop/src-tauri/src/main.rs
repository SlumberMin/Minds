// Minds desktop entry point. The subsystem attribute hides the console window
// in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Same upstream dependency tree as the lib target; see lib.rs for the reason.
#![allow(clippy::multiple_crate_versions)]

fn main() {
    minds_desktop_lib::run();
}
