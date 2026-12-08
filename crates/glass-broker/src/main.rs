//! The broker: one Windows Graphics Capture per user session.
//!
//! The capture of the monitor and the blur pipeline are expensive, so the
//! first glass app starts the broker and every later app attaches to it
//! through shared handles. The broker is a session-wide singleton and exits
//! when the session ends.
//!
//! This binary is only a trampoline: all the work lives in the crate, so the
//! broker always speaks the same protocol build as the app that spawned it.

#[cfg(target_os = "windows")]
fn main() {
    liquid_glass::broker::run();
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!(
        "glass-broker only runs on Windows: the native glass surface is built on \
         Windows Graphics Capture and D3D11."
    );
}
