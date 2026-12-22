//! Running a compiled program.

use std::io::{self, Write};

use wasmtime::{Caller, Config, Engine, Extern, Linker, Module, Store};

#[derive(Debug, thiserror::Error)]
pub enum ProgramError {
    #[error("This program was built for another Keela runtime or system. Build it again. ({0:#})")]
    Incompatible(wasmtime::Error),

    #[error("The program stopped: {0:#}")]
    Failed(wasmtime::Error),
}

/// The settings that both the compiler and the runtime use.
///
/// Native code loads only into an engine with the settings it was compiled with, so they have
/// one definition.
pub fn config() -> Config {
    Config::new()
}

/// Runs native code that `keela-compiler` produced, and returns the program's exit code.
///
/// # Safety
///
/// The bytes must come unchanged from `keela-compiler`. They are machine code, which the engine
/// checks for its version and settings but cannot check for harm. A packed executable meets
/// this as any executable does: whoever can change its program can change its runtime too.
#[allow(unsafe_code)]
pub unsafe fn run(native: &[u8]) -> Result<i32, ProgramError> {
    let engine = Engine::new(&config()).map_err(ProgramError::Failed)?;

    // SAFETY: the caller upholds this function's contract, which is the same one.
    let module =
        unsafe { Module::deserialize(&engine, native) }.map_err(ProgramError::Incompatible)?;

    start(&engine, &module).map_err(ProgramError::Failed)
}

fn start(engine: &Engine, module: &Module) -> wasmtime::Result<i32> {
    let mut linker = Linker::new(engine);
    let mut store = Store::new(engine, ());

    linker.func_wrap("keela", "print", print)?;

    let instance = linker.instantiate(&mut store, module)?;

    let result = instance.get_typed_func::<(), i32>(&mut store, "main")?.call(&mut store, ());

    // Text without a final newline is still waiting here, and an error at exit would be lost.
    let flushed = io::stdout().flush();
    let code = result?;

    flushed?;

    Ok(code)
}

fn print(mut caller: Caller<'_, ()>, start: u32, length: u32) -> wasmtime::Result<()> {
    let memory = caller.get_export("memory").and_then(Extern::into_memory);
    let memory = memory.ok_or_else(|| wasmtime::Error::msg("the program has no memory"))?;

    let start = start as usize;
    let text = memory.data(&caller).get(start..start.saturating_add(length as usize));
    let text = text.ok_or_else(|| wasmtime::Error::msg("the text is outside the memory"))?;

    io::stdout().write_all(text)?;

    Ok(())
}
