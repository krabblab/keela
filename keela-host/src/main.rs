//! The executable that `keela build` packs a program onto.

use std::{env, fs::File, process::ExitCode};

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

#[allow(unsafe_code)]
fn start() -> Result<i32, Box<dyn std::error::Error>> {
    let mut executable = File::open(env::current_exe()?).map_err(ExecutableError::Read)?;
    let program = unpack(&mut executable)?;

    // SAFETY: the program is part of this executable, so it is trusted exactly as this code is.
    Ok(unsafe { run(&program) }?)
}
