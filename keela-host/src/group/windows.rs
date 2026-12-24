//! Jobs, which end with everything in them when the last one who holds them lets go. That includes
//! the end of the program itself, whatever ended it.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Arc, Mutex, PoisonError};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;

use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};

use super::Hold;

#[derive(Debug, Clone)]
pub(crate) struct Group(Arc<Mutex<Option<OwnedHandle>>>);

impl Group {
    /// Starts a command in a job of its own. With a limit, everything in it together can have so many bytes
    /// of memory.
    pub fn start(command: &mut Command, hold: Hold) -> io::Result<(Child, Self)> {
        let job = job(hold.memory)?;

        // It runs only once it is in the job, so nothing that it starts can be outside.
        let mut child = command.creation_flags(CREATE_SUSPENDED).spawn()?;

        if let Err(error) = put(&child, &job).and_then(|()| resume(&child)) {
            child.kill()?;
            child.wait()?;

            return Err(error);
        }

        Ok((child, Self(Arc::new(Mutex::new(Some(job))))))
    }

    /// Nothing gets out of the job.
    #[allow(clippy::unused_self)]
    pub fn look(&self) {}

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

/// Lets a command run that waits since its start. It has only one thread until then.
#[allow(unsafe_code)]
fn resume(child: &Child) -> io::Result<()> {
    let process = child.id();

    // SAFETY: the list and the thread are new handles that belong to nobody else. The entry has the size that it says,
    // and lives longer than the calls that fill it.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);

        if list == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }

        let list = OwnedHandle::from_raw_handle(list);

        let mut entry =
            THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };

        let mut has_more = Thread32First(list.as_raw_handle(), &raw mut entry) != 0;

        while has_more {
            if entry.th32OwnerProcessID == process {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);

                if thread.is_null() {
                    return Err(io::Error::last_os_error());
                }

                let thread = OwnedHandle::from_raw_handle(thread);

                return if ResumeThread(thread.as_raw_handle()) == u32::MAX {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                };
            }

            has_more = Thread32Next(list.as_raw_handle(), &raw mut entry) != 0;
        }
    }

    Err(io::Error::other("its first thread is not there"))
}
