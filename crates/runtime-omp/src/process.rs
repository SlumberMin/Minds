//! Keep a stop handle outside the worker even while the RPC handshake or a
//! request is blocked. A cancellation before spawn must also reap a late child.
use minds_process_job::ProcessJob;
use std::process::Child;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub(super) struct RuntimeProcess(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    running: Option<(Child, ProcessJob)>,
    stopped: bool,
}

impl RuntimeProcess {
    pub(super) fn own(&self, mut child: Child) -> std::io::Result<()> {
        let mut state = self.0.lock().expect("runtime process");
        let result = if state.stopped {
            Err(std::io::Error::other("runtime startup cancelled"))
        } else {
            ProcessJob::new().and_then(|job| {
                job.assign(&child)?;
                Ok(job)
            })
        };
        match result {
            Ok(job) => {
                state.running = Some((child, job));
                Ok(())
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(error)
            }
        }
    }

    pub(super) fn stop(&self) {
        let mut state = self.0.lock().expect("runtime process");
        state.stopped = true;
        if let Some((mut child, job)) = state.running.take() {
            // On Windows the job also closes inherited pipe handles in MCP
            // descendants. On other systems kill the owned process directly.
            drop(job);
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_child_cannot_survive_cancellation() {
        let process = RuntimeProcess::default();
        process.stop();
        let child = minds_runtime::console::hide_window(
            std::process::Command::new(std::env::current_exe().unwrap()).arg("--list"),
        )
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
        assert!(process.own(child).is_err());
        assert!(process.0.lock().unwrap().running.is_none());
    }
}
