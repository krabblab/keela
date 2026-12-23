//! Works out the constants of a project, to find those that have no value.
//!
//! They run as the same code as in a program, with the same results. Only what they may take
//! differs: a stranger's setup is checked before anybody trusts it.

use std::io;

use keela_host::{Options, ProgramError};
use keela_types::{Checked, Problem};
use wasmtime::{Engine, Module, OptLevel};

use crate::module::Program;
use crate::{CompileError, problem, too_large};

/// How many steps all constants of a project may take together, which is about a second.
const STEPS: u64 = 200_000_000;

/// How many bytes their values may take.
const MEMORY: usize = 256_000_000;

/// Works out every constant, and gives the first mistake that shows only then.
///
/// # Errors
///
/// Fails only because of a mistake in Keela.
pub fn evaluate(checked: &Checked<'_>) -> Result<Option<Problem>, CompileError> {
    if checked.constants().is_empty() {
        return Ok(None);
    }

    let output = match Program::new(checked).finish(None) {
        Ok(output) => output,
        Err(part) => return Ok(Some(too_large(&part))),
    };

    let mut config = keela_host::config();

    // Each part runs once, so making it fast takes longer than running it.
    config.cranelift_opt_level(OptLevel::None);
    config.consume_fuel(true);

    let module = Engine::new(&config).and_then(|engine| Module::new(&engine, &output.wasm));
    let module = module.map_err(CompileError)?;
    let options = Options { memory: MEMORY, steps: Some(STEPS), output: Box::new(io::sink()) };

    let stop = match keela_host::execute(&module, output.image.clone(), &["start"], options) {
        Ok(_) => return Ok(None),
        Err(ProgramError::Stopped { stop, .. }) => stop,
        Err(error) => return Err(CompileError(wasmtime::Error::new(error))),
    };

    match problem(&output, &stop) {
        Some(problem) => Ok(Some(problem)),
        None => Err(CompileError(wasmtime::Error::new(stop))),
    }
}
