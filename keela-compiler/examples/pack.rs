//! Builds `hello.wat` into one executable: `pack RUNTIME OUTPUT`.
//!
//! `keela-scripts/footprint.py` measures the result. `keela build` replaces this later.

use std::{env, error::Error, fs, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    let usage = "usage: pack RUNTIME OUTPUT";
    let runtime = arguments.next().ok_or(usage)?;
    let output = arguments.next().ok_or(usage)?;

    let started = Instant::now();
    let wasm = wat::parse_str(include_str!("hello.wat"))?;
    let program = keela_compiler::native(&wasm)?;

    fs::copy(&runtime, &output)?;
    fs::write(&output, keela_host::pack(&fs::read(&runtime)?, &program)?)?;

    println!("{}", started.elapsed().as_micros());
    Ok(())
}
