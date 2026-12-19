//! OPT-IN (cargo feature `job-object`, off by default): Windows Job Object so shells never outlive the app (`KILL_ON_JOB_CLOSE`).
//! Off by default because job membership can break COM / AppX activation inside the shell (PowerShell WinGet module crash, Fix 01).
//! Without it, orphans are prevented by dropping the ConPTY master and by `PtyManager::kill_all` (TerminateProcess + `taskkill /T /F`).
//! Only the shell process itself is adopted; with `SILENT_BREAKAWAY_OK` its children (GUI apps the user
//! starts from the terminal) are NOT part of the job and survive.

/// True when the job-object feature is compiled in.
pub const ENABLED: bool = cfg!(all(windows, feature = "job-object"));

/// Put the process into the app-wide kill-on-close job. No-op (and infallible) on other platforms.
pub fn adopt(pid: u32) {
    #[cfg(all(windows, feature = "job-object"))]
    imp::adopt(pid);
    #[cfg(not(all(windows, feature = "job-object")))]
    let _ = pid;
}

#[cfg(all(windows, feature = "job-object"))]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    /// The job handle lives for the whole process lifetime (closed by the OS on exit, which kills the members).
    static JOB: OnceLock<usize> = OnceLock::new();

    fn job() -> Option<HANDLE> {
        let raw = *JOB.get_or_init(|| unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return 0;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(handle);
                return 0;
            }
            handle as usize
        });
        if raw == 0 {
            None
        } else {
            Some(raw as HANDLE)
        }
    }

    pub fn adopt(pid: u32) {
        let Some(job) = job() else { return };
        unsafe {
            let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if process.is_null() {
                return;
            }
            // Failure (e.g. the process already belongs to a non-nestable job) is harmless: the explicit kill path still works.
            AssignProcessToJobObject(job, process);
            CloseHandle(process);
        }
    }
}
