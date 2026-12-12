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

/// Wait for a spawned child with a deadline, draining both pipes on
/// threads so a chatty child cannot block on a full pipe while we poll.
/// On expiry the child is killed and reaped and a `TimedOut` error returned.
///
/// This is the shared implementation behind the git runner, the OMP CLI
/// queries and capability verification — the places that previously each
/// carried their own copy of this loop.
pub fn wait_bounded(
    mut child: std::process::Child,
    timeout: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!("命令超时（{} 秒）", timeout.as_secs()),
                ));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(e);
            }
        }
    };
    Ok(std::process::Output {
        status,
        stdout: out_thread.join().unwrap_or_default(),
        stderr: err_thread.join().unwrap_or_default(),
    })
}

/// Spawn `command` and wait with a deadline (see `wait_bounded`).
pub fn output_bounded(
    command: &mut Command,
    timeout: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = command.spawn()?;
    wait_bounded(child, timeout)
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
