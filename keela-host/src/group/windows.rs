//! Jobs, which end with everything in them when the last one who holds them lets go. That includes
//! the end of the program itself, whatever ended it.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::{Child, Command, ExitStatus};
use std::sync::{Arc, Mutex, PoisonError};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

#[derive(Debug, Clone)]
pub(crate) struct Group(Arc<Mutex<Option<OwnedHandle>>>);

impl Group {
    /// Starts a command in a job of its own. With a limit, everything in it together can have so many bytes
    /// of memory.
    pub fn start(command: &mut Command, memory: Option<u64>) -> io::Result<(Child, Self)> {
        let job = job(memory)?;
        let mut child = command.spawn()?;

        if let Err(error) = put(&child, &job) {
            // It can have ended already, and then there is nothing to hold.
            if child.try_wait()?.is_none() {
                child.kill()?;
                child.wait()?;

                return Err(error);
            }
        }

        Ok((child, Self(Arc::new(Mutex::new(Some(job))))))
    }

    /// The job takes care of it.
    #[allow(clippy::unused_self)]
    pub fn is_within(&self, _: u64) -> bool {
        true
    }

    /// Nothing on Windows asks a command without a window to end.
    pub fn ask_to_stop(&self) {
        self.stop();
    }

    pub fn stop(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }

    /// Waits for the command, and ends what it left behind.
    pub fn wait(self, mut child: Child) -> io::Result<ExitStatus> {
        let ended = child.wait();

        self.stop();

        ended
    }
}

/// The system ends the jobs together with the program.
pub(crate) fn watch() {}

#[allow(unsafe_code)]
fn job(memory: Option<u64>) -> io::Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();

    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

    if let Some(memory) = memory {
        limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        limits.JobMemoryLimit = usize::try_from(memory).unwrap_or(usize::MAX);
    }

    // SAFETY: a job without a name and attributes needs no pointers. The handle is new and belongs to
    // nobody else, and the limits live longer than the call that reads them, with their own size.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());

        if job.is_null() {
            return Err(io::Error::last_os_error());
        }

        let job = OwnedHandle::from_raw_handle(job);

        let is_set = SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        );

        if is_set == 0 { Err(io::Error::last_os_error()) } else { Ok(job) }
    }
}

#[allow(unsafe_code)]
fn put(child: &Child, job: &OwnedHandle) -> io::Result<()> {
    // SAFETY: both handles are open for as long as their owners live, which is longer than this.
    let is_in = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };

    if is_in == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}
