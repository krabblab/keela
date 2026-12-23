//! The executable that `keela build` packs a program onto.

use std::{fs::File, hint, io, process::ExitCode};

use keela_host::{
    ExecutableError, Options, ProgramError, RUNTIME_MARK, Stop, Why, printable, run, unpack,
};

static MARK: [u8; 64] = RUNTIME_MARK;

fn main() -> ExitCode {
    // Linkers drop what nothing uses.
    hint::black_box(&MARK);

    match start() {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            eprintln!("{}", printable(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

// On Linux this is the running file itself, even when another one has just taken its place, as an
// update does.
#[cfg(target_os = "linux")]
fn this_executable() -> io::Result<File> {
    File::open("/proc/self/exe")
}

#[cfg(not(target_os = "linux"))]
fn this_executable() -> io::Result<File> {
    File::open(std::env::current_exe()?)
}

#[allow(unsafe_code)]
fn start() -> Result<(), Box<dyn std::error::Error>> {
    let mut executable = this_executable().map_err(ExecutableError::Read)?;
    let program = unpack(&mut executable)?;

    // SAFETY: the program comes from the file of this executable. Whoever could change that file
    // could change this code too, so it is trusted exactly as this code is.
    match unsafe { run(&program, Options::default()) } {
        // Nobody is left to read an error either.
        Ok(_) | Err(ProgramError::Stopped { stop: Stop { why: Why::Unread, .. }, .. }) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
