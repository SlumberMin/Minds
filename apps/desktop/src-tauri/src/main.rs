// Minds desktop entry point. The subsystem attribute hides the console window
// in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    minds_desktop_lib::run();
}
