//! A program and everything it starts, on Windows. `taskkill /T` is not enough: it looks at what
//! there is, takes some 100 ms to end it, and what starts meanwhile goes on. In a job object, what a
//! program starts is born inside, and all of it ends at once.
//!
//! Four calls that std does not have and need `unsafe`, and one to own what the first one gives.
//! Nothing else in ymd goes this way.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use tokio::process::Child;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_BASIC_LIMIT_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// Dropped, everything in it ends, also when it is ymd that ends.
#[derive(Debug)]
pub struct Job(OwnedHandle);

#[allow(unsafe_code)]
impl Job {
    /// Puts `child`, which has just started, in a job of its own.
    pub fn of(child: &Child) -> io::Result<Self> {
        let process = child
            .raw_handle()
            .ok_or_else(|| io::Error::other("it has already ended"))?;
        // SAFETY: both can be null: no program inherits it, and it has no name.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: it has just been made and is a valid handle that nobody else has or closes.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                ..Default::default()
            },
            ..Default::default()
        };
        let size = u32::try_from(size_of_val(&limits)).map_err(io::Error::other)?;
        // SAFETY: the job is open, and `limits` is of the type this class asks for, with its size,
        // and lives until the call returns.
        succeeded(unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                size,
            )
        })?;
        // SAFETY: the job is open, and `child` keeps the handle of its process open.
        succeeded(unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), process) })?;
        Ok(job)
    }

    /// Ends everything in it.
    pub fn end(&self) -> io::Result<()> {
        // SAFETY: the job is open.
        succeeded(unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) })
    }
}

fn succeeded(answer: i32) -> io::Result<()> {
    if answer == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
