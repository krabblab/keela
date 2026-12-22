//! The executable that `keela build` packs a program onto.

use std::{fs::File, io, process::ExitCode};

use keela_host::{ExecutableError, run, unpack};

fn main() -> ExitCode {
    match start() {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),

        Err(error) => {
            eprintln!("{error}");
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
fn start() -> Result<i32, Box<dyn std::error::Error>> {
    let mut executable = this_executable().map_err(ExecutableError::Read)?;
    let program = unpack(&mut executable)?;

    // SAFETY: the program comes from the file of this executable. Whoever could change that file
    // could change this code too, so it is trusted exactly as this code is.
    Ok(unsafe { run(&program) }?)
}
