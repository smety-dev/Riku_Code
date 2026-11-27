//! Windows lifetime ownership for the managed llama.cpp process tree.
use std::{
    io,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
    ptr,
};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};

pub struct EngineJob(OwnedHandle);

impl EngineJob {
    pub fn new() -> io::Result<Self> {
        // SAFETY: null arguments request a non-inheritable, unnamed job.
        let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the successful creation transferred ownership of this handle.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the handle and correctly sized limits buffer are live for the call.
        let success = unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    pub fn attach(&self, child: &Child) -> io::Result<()> {
        // SAFETY: both handles remain live, and child is the process we just spawned.
        let success = unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    #[test]
    #[ignore = "fixture for the Windows job cleanup test"]
    fn waiting_child() {
        println!("WINDOWS_JOB_FIXTURE_READY");
        thread::sleep(Duration::from_secs(30));
    }

    #[test]
    fn closing_job_terminates_owned_child() {
        let job = EngineJob::new().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "engine_job::tests::waiting_child", "--ignored", "--nocapture"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.ends_with("WINDOWS_JOB_FIXTURE_READY") {
                    let _ = ready_tx.send(());
                    break;
                }
            }
        });
        let attached = job.attach(&child);
        let ready = attached.is_ok()
            && ready_rx.recv_timeout(Duration::from_secs(5)).is_ok()
            && child.try_wait().unwrap().is_none();
        drop(job);

        let deadline = Instant::now() + Duration::from_secs(5);
        while ready && Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                reader.join().unwrap();
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
        reader.join().unwrap();
        attached.unwrap();
        assert!(ready, "child did not reach the fixture before job closure");
        panic!("closing the job did not terminate its running child");
    }
}
