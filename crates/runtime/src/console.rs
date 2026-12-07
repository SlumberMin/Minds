//! Keeping console child processes from opening a window.
//!
//! Minds is a GUI-subsystem binary. On Windows, launching a console program from
//! one gives it a **new console window** unless `CREATE_NO_WINDOW` is set — so
//! every `omp`, `git` and settings call flashed a black window over the app,
//! which reads as a bug even though the command worked.
//!
//! Lives in `minds-runtime` because every crate that spawns something needs it,
//! and three copies of a `creation_flags` call is how they drift.

use std::process::Command;

/// Stop `command` from opening a console window.
///
/// On non-Windows targets this is a no-op: the concept only exists there, and a
/// desktop session's shell spawning a child never opens a window anyway.
pub fn hide_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW` from `winbase.h`.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The call must not consume the command, so a call site can keep
    /// configuring it afterwards — which every call site does.
    #[test]
    fn leaves_the_command_usable() {
        let mut command = Command::new("cmd");
        hide_window(&mut command);
        command.arg("/c").arg("echo");
        assert_eq!(
            command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["/c", "echo"]
        );
    }
}
