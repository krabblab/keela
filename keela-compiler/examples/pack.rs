//! Builds `hello.keela` into one executable: `pack RUNTIME OUTPUT`.
//!
//! `keela-scripts/footprint.py` measures the result. `keela build` replaces this later.

use std::{collections::HashMap, env, error::Error, fs, time::Instant};

use keela_types::{Project, checked};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    let usage = "usage: pack RUNTIME OUTPUT";
    let runtime = arguments.next().ok_or(usage)?;
    let output = arguments.next().ok_or(usage)?;

    let started = Instant::now();
    let files = HashMap::from([("main".to_owned(), include_str!("hello.keela").to_owned())]);
    let project = Project::load(&files, "main")?;
    let checked = checked(&project).map_err(|_| "the example has a mistake")?;
    let main = keela_compiler::main_of(&checked).ok_or("the example has no main")?;
    let compiled = keela_compiler::compile(&checked, main).map_err(|_| "it is too large")?;
    let program = compiled.native()?.bytes()?;

    fs::copy(&runtime, &output)?;
    fs::write(&output, keela_host::pack(&fs::read(&runtime)?, &program)?)?;

    println!("{}", started.elapsed().as_micros());
    Ok(())
}
