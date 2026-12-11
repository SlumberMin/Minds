//! Kill a child's whole process tree when its owner goes away.
//!
//! `npx`-launched MCP servers spawn node, which may spawn Chromium. Killing
//! only the direct child leaves the rest running. A Job Object with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` ends every process in it when the
//! last handle closes — including when Minds itself crashes.
//!
//! On non-Windows targets this is a no-op that always succeeds.

use std::process::Child;

/// Owns a job; dropping it kills every process assigned to it.
pub struct ProcessJob {
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

// SAFETY: a job handle is a kernel object handle, usable from any thread.
unsafe impl Send for ProcessJob {}
unsafe impl Sync for ProcessJob {}

impl ProcessJob {
    #[cfg(windows)]
    pub fn new() -> std::io::Result<Self> {
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        use windows::core::PCWSTR;
        // SAFETY: plain Win32 calls with valid arguments; the handle is owned
        // by the returned value and closed exactly once in Drop.
        unsafe {
            let handle = CreateJobObjectW(None, PCWSTR::null()).map_err(std::io::Error::other)?;
            let job = Self { handle };
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.handle,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                u32::try_from(std::mem::size_of_val(&info)).unwrap_or(u32::MAX),
            )
            .map_err(std::io::Error::other)?;
            Ok(job)
        }
    }

    #[cfg(not(windows))]
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {})
    }

    /// Put `child` (and everything it spawns afterwards) into the job.
    #[cfg(windows)]
    pub fn assign(&self, child: &Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        // SAFETY: the child's handle stays valid while `child` is borrowed.
        unsafe {
            AssignProcessToJobObject(self.handle, HANDLE(child.as_raw_handle()))
                .map_err(std::io::Error::other)
        }
    }

    #[cfg(not(windows))]
    pub fn assign(&self, _child: &Child) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for ProcessJob {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: the handle was created in `new` and is closed only here.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    #[test]
    fn dropping_the_job_kills_the_child() {
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Sleep 60"])
            .spawn()
            .expect("spawn");
        let job = ProcessJob::new().expect("job");
        job.assign(&child).expect("assign");
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if child.try_wait().expect("wait").is_some() {
                return;
            }
            assert!(Instant::now() < deadline, "child survived its job");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
