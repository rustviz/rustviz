//! Keep the runner's descendants in a job from the first instruction.

use std::{
    io,
    mem::{size_of, zeroed},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command},
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
            JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
            TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::{
            OpenThread, ResumeThread, CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED,
            THREAD_SUSPEND_RESUME,
        },
    },
};

pub(super) struct Job(OwnedHandle);

impl Job {
    pub(super) fn spawn(cmd: &mut Command) -> io::Result<(Child, Self)> {
        // SAFETY: Null security attributes make the handle non-inheritable.
        let job = unsafe { own_handle(CreateJobObjectW(null(), null()))? };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The handle is a job and the size matches the information class.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut child = cmd
            .creation_flags(CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP)
            .spawn()?;
        // SAFETY: Both handles are live. The initial thread has not run yet.
        let attached =
            unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
        let started = if attached != 0 {
            resume_primary_thread(&child)
        } else {
            Err(io::Error::last_os_error())
        };
        if let Err(e) = started {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok((child, Self(job)))
    }

    pub(super) fn terminate(&self) {
        // SAFETY: The handle is a live job. No new members can run after termination.
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return;
        }
        // Windows can still be closing file handles after termination is
        // requested. Give the job a bounded chance to release the crate.
        let until = Instant::now() + Duration::from_secs(1);
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        while Instant::now() < until {
            // SAFETY: The handle and writable buffer match the information class.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    null_mut(),
                )
            };
            if ok == 0 || info.ActiveProcesses == 0 {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

// Stable Command exposes the process handle but not the primary thread's
// handle. A just-created suspended process has one thread in the snapshot.
fn resume_primary_thread(child: &Child) -> io::Result<()> {
    // SAFETY: The snapshot and opened thread handles are owned by this function.
    unsafe {
        let snapshot = own_handle(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0))?;
        let mut entry: THREADENTRY32 = zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut found = Thread32First(snapshot.as_raw_handle(), &mut entry);
        let mut primary = None;
        while found != 0 {
            if entry.th32OwnerProcessID == child.id() {
                if primary.replace(entry.th32ThreadID).is_some() {
                    return Err(io::Error::other("suspended runner has multiple threads"));
                }
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            found = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        let id = primary
            .ok_or_else(|| io::Error::other("could not find the suspended runner thread"))?;
        let thread = own_handle(OpenThread(THREAD_SUSPEND_RESUME, 0, id))?;
        if ResumeThread(thread.as_raw_handle()) == u32::MAX {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The caller transfers ownership of a Win32 handle on success.
unsafe fn own_handle(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The caller supplied a newly created, valid handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{error_kind, run_local_in, ErrorKind};
    use std::{env, fs, os::windows::fs::OpenOptionsExt, path::Path, sync::atomic::AtomicBool};

    fn fixture(mode: &str, ready: &Path) -> Command {
        let mut cmd = Command::new(env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "runner_windows::tests::runner_fixture",
            "--nocapture",
        ])
        .env("RV_TEST_JOB_MODE", mode)
        .env("RV_TEST_JOB_READY", ready);
        cmd
    }

    #[test]
    fn runner_fixture() {
        let mode = env::var("RV_TEST_JOB_MODE").unwrap_or_default();
        if mode.is_empty() {
            return;
        }
        let ready = env::var_os("RV_TEST_JOB_READY").unwrap();
        let ready = Path::new(&ready);
        if mode == "launcher" {
            // Deliberately leave a descendant holding both output pipes.
            let _ = fixture("descendant", ready).spawn().unwrap();
        } else {
            let _locked = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open("src/lib.rs")
                .unwrap();
            fs::write(ready, "").unwrap();
            thread::sleep(Duration::from_secs(10));
        }
    }

    #[test]
    fn timeout_terminates_the_job_and_releases_the_crate() {
        let work = tempfile::tempdir().unwrap();
        let temp = tempfile::tempdir_in(work.path()).unwrap();
        let root = temp.path().to_path_buf();
        let ready = work.path().join("descendant-ready");
        let result = run_local_in(
            temp,
            "fn main() {}",
            |cwd| {
                let mut cmd = fixture("launcher", &ready);
                cmd.current_dir(cwd);
                cmd
            },
            Duration::from_secs(3),
            &AtomicBool::new(false),
        );
        assert!(ready.exists(), "the descendant never opened the crate");
        let error = result.unwrap_err();
        assert_eq!(error_kind(error.as_ref()), ErrorKind::Timeout, "{error}");
        assert!(!root.exists(), "render left {} behind", root.display());
    }
}
