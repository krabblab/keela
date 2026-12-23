//! Compiles a program to native code and runs it, as `keela run` does.

use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use keela_compiler::compile;
use keela_host::{Options, ProgramError, Usage};
use keela_syntax::Code;
use keela_types::{Project, checked};

/// Keeps what a program prints.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<u8>>>);

impl Write for Kept {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct Ran {
    /// What it printed, and then the error that ended it.
    pub text: String,
    #[allow(dead_code, reason = "not every test measures")]
    pub usage: Option<Usage>,
}

/// Compiles a project whose main file is `main`, if it has a function to begin with.
pub fn compiles(files: &HashMap<String, String>) -> Option<Vec<u8>> {
    let project = Project::load(files, "main").unwrap();

    let checked = checked(&project).unwrap_or_else(|problems| {
        let problems: Vec<_> = problems.iter().map(|problem| project.describe(problem)).collect();

        panic!("{}", problems.join("\n"));
    });

    let compiled = match compile(&checked) {
        Ok(compiled) => compiled,
        Err(problem) if problem.diagnostic.code == Code::Start => return None,
        Err(problem) => panic!("{}", project.describe(&problem)),
    };

    Some(compiled.native().unwrap().bytes().unwrap())
}

/// Runs a project whose main file is `main`.
pub fn run(files: &HashMap<String, String>, memory: usize) -> Ran {
    let program = compiles(files).expect("a program has a main");
    let kept = Kept::default();
    let options = Options { memory, steps: None, output: Box::new(kept.clone()), keep: Vec::new() };

    // SAFETY: the program comes from the compiler.
    #[allow(unsafe_code)]
    let ended = unsafe { keela_host::run(&program, options) };

    let mut text = String::from_utf8(kept.0.lock().unwrap().clone()).unwrap();

    let usage = match ended {
        Ok(usage) => Some(usage),

        Err(ProgramError::Stopped { line, .. }) => {
            text += &line;
            text += "\n";
            None
        }

        Err(error) => panic!("{error}"),
    };

    Ran { text, usage }
}

#[allow(dead_code, reason = "not every test needs it")]
pub fn run_main(source: &str) -> Ran {
    let files = HashMap::from([("main".to_owned(), source.to_owned())]);

    run(&files, keela_host::MEMORY)
}
