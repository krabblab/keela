//! Running a compiled program.

use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

use keela_target::is_hidden;
use rust_decimal::Decimal;
use wasmtime::{Collector, Config, Engine, Linker, Module, Store};

use crate::agents::Agents;
use crate::decimal;
use crate::image::{Image, Literal};
use crate::memory::{Charge, Meter};
use crate::operations;
use crate::permissions::Reach;
use crate::setups::Teller;
use crate::state::{Outcome, Shared, State, wrong};
use crate::stop::{Stop, Why};
use crate::value::{Node, Part, Value};

/// How much memory the values of a program may take, unless somebody says otherwise.
pub const MEMORY: usize = 1_000_000_000;

/// How much stack the functions of a program get, before too many wait for each other.
const PROGRAM_STACK_BYTES: usize = 2 * 1024 * 1024;

/// The room for references before the engine looks for some that nobody holds. Its own choice is so
/// small that it would do little else.
const FIRST_HEAP_BYTES: u64 = 4 * 1024 * 1024;

/// The stack of each thread that runs a program. Beyond what the program gets, it has to hold the
/// deepest value while that is compared or dropped.
pub(crate) const STACK_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProgramError {
    #[error("This program was built for another Keela runtime or system. Build it again. ({0})")]
    Incompatible(String),

    #[error("The runtime could not start: {0}")]
    Start(String),

    /// The program ended early, with everything about it in one line.
    #[error("{line}")]
    Stopped { stop: Stop, line: String },
}

/// What a program may use, and where its output goes.
pub struct Options {
    /// How many bytes its values may take.
    pub memory: usize,
    /// How many steps it may take. It needs an engine that counts them.
    pub steps: Option<u64>,
    pub output: Box<dyn Write + Send>,
    /// The constants to tell about afterwards, which hold a part of a setup or a list of them.
    pub keep: Vec<u32>,
    /// The agents that somebody agreed to. Without them, the program looks for those of this computer.
    pub agents: Option<Agents>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            memory: MEMORY,
            steps: None,
            output: standard_output(),
            keep: Vec::new(),
            agents: None,
        }
    }
}

fn standard_output() -> Box<dyn Write + Send> {
    let output = std::io::stdout();

    if output.is_terminal() { Box::new(Screen(output)) } else { Box::new(output) }
}

/// A terminal that a text cannot change. What an agent or a host answers could move the cursor, and hide what somebody
/// has to read. A file or a pipe gets each text as it is.
struct Screen<W>(W);

impl<W: Write> Write for Screen<W> {
    /// Each call has whole letters, because only `print` writes here.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(bytes);

        let shown: String = text
            .char_indices()
            .map(|(at, letter)| match letter {
                '\n' | '\t' => letter,
                '\r' if text[at..].starts_with("\r\n") => letter,
                _ if is_hidden(letter) => char::REPLACEMENT_CHARACTER,
                _ => letter,
            })
            .collect();

        self.0.write_all(shown.as_bytes())?;

        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// What is left of a program that ran.
#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    /// The most bytes that its values took.
    pub memory: usize,
    /// Each constant that was asked for. There is none in the place of one that is too large.
    pub kept: Vec<Option<keela_target::Value>>,
}

/// The settings that both the compiler and the runtime use.
///
/// Native code loads only into an engine with the settings it was compiled with, so they have
/// one definition.
pub fn config() -> Config {
    let mut config = Config::new();

    // Values are held by counting, which is all they need, because none can hold itself.
    config.collector(Collector::DeferredReferenceCounting);
    config.gc_heap_initial_size(FIRST_HEAP_BYTES);
    config.max_wasm_stack(PROGRAM_STACK_BYTES);

    config
}

/// Runs a program that `keela-compiler` produced.
///
/// # Errors
///
/// Fails when the program is not for this runtime, and when it ends with a failure.
///
/// # Safety
///
/// The bytes must come unchanged from `keela-compiler`. They are machine code, which the engine
/// checks for its version and settings but cannot check for harm. A packed executable meets
/// this as any executable does: whoever can change its program can change its runtime too.
#[allow(unsafe_code)]
pub unsafe fn run(program: &[u8], options: Options) -> Result<Usage, ProgramError> {
    let incompatible = |cause: String| ProgramError::Incompatible(cause);
    let (image, native) = Image::split(program).map_err(|error| incompatible(error.to_string()))?;

    let engine =
        Engine::new(&config()).map_err(|error| ProgramError::Start(format!("{error:#}")))?;

    // SAFETY: the caller upholds this function's contract, which is the same one.
    let module = unsafe { Module::deserialize(&engine, native) }
        .map_err(|error| incompatible(format!("{error:#}")))?;

    run_module(&module, image, options)
}

/// Runs a program that is in memory already.
///
/// # Errors
///
/// Fails when the program ends with a failure.
pub fn run_module(module: &Module, image: Image, options: Options) -> Result<Usage, ProgramError> {
    execute(module, image, &["start", "main"], options)
}

/// Calls some functions of a program one after the other.
///
/// # Errors
///
/// Fails when the program ends with a failure.
pub fn execute(
    module: &Module,
    image: Image,
    functions: &[&str],
    options: Options,
) -> Result<Usage, ProgramError> {
    let image = Arc::new(image);

    // The main thread has a small stack on some systems, and nobody can make it larger.
    let ended = thread::scope(|scope| {
        let run = || start(module, &image, functions, options);
        let started = thread::Builder::new().stack_size(STACK_BYTES).spawn_scoped(scope, run);

        match started {
            Ok(running) => running.join().unwrap_or_else(|_| Err(wrong("the runtime crashed"))),
            Err(error) => Err(wrong(&format!("no thread could start: {error}"))),
        }
    });

    ended.map_err(|error| {
        let stop = Stop::of(&error, &image);
        let line = stop.describe(&image);

        ProgramError::Stopped { stop, line }
    })
}

fn start(
    module: &Module,
    image: &Arc<Image>,
    functions: &[&str],
    options: Options,
) -> Outcome<Usage> {
    let mut linker = Linker::new(module.engine());

    operations::add_to(&mut linker)?;

    if !image.permissions.run.is_empty() || !image.permissions.ask.is_empty() {
        crate::group::watch();
    }

    let meter = Arc::new(Meter::new(options.memory));

    let literals = image.literals.iter().map(|literal| made(literal, &meter));

    // One thread of its own for each processor is enough for work, and waiting needs a few.
    let threads = thread::available_parallelism().map_or(1, usize::from).clamp(4, 16);

    let shared = Arc::new(Shared {
        literals: literals.collect::<Outcome<_>>()?,
        constants: (0..image.constants).map(|_| OnceLock::new()).collect(),
        image: image.clone(),
        meter: meter.clone(),
        output: Mutex::new(options.output),
        reach: Reach::new(&image.permissions),
        agents: options.agents.unwrap_or_else(|| Agents::find(&image.permissions)),
        module: module.clone(),
        linker: OnceLock::from(linker),
        counts: options.steps.is_some(),
        threads: Mutex::new(threads),
        running: AtomicUsize::new(0),
        is_stopping: AtomicBool::new(false),
        asking: Mutex::default(),
        requests: Arc::default(),
        calls: AtomicUsize::new(0),
    });

    let mut store = Store::new(module.engine(), State::new(shared.clone()));

    if let Some(steps) = options.steps {
        store.set_fuel(steps)?;
    }

    let linker = shared.linker.get().ok_or_else(|| wrong("nothing is linked"))?;
    let instance = linker.instantiate(&mut store, module)?;

    let ended = functions.iter().try_for_each(|name| {
        instance.get_typed_func::<(), ()>(&mut store, name)?.call(&mut store, ())
    });

    // Text without a final newline is still waiting here, and an error at exit would be lost.
    let flushed = shared.output.lock().map_or(Ok(()), |mut output| output.flush());

    ended?;

    let mut teller = Teller::new(image);

    let kept = options.keep.iter().map(|constant| {
        let value = shared.constants.get(*constant as usize).and_then(OnceLock::get)?;

        teller.told(value)
    });

    let kept = kept.collect();

    flushed.map_err(|error| Stop::because(Why::Output(error.to_string())))?;

    Ok(Usage { memory: meter.peak(), kept })
}

fn made(literal: &Literal, meter: &Arc<Meter>) -> Outcome<Value> {
    Ok(match literal {
        Literal::Nothing => Value::Nothing,
        Literal::None => Value::None,

        Literal::Text(text) => {
            let charge = Charge::new(meter, text.len());

            Value::Text(Node::new(text.as_str().into(), 0, charge))
        }

        Literal::Secret(name) => {
            let charge = Charge::new(meter, name.len());
            let name = Node::new(name.as_str().into(), 0, charge);
            let charge = Charge::new(meter, size_of::<Node<Vec<Part>>>() + size_of::<Part>());

            Value::Secret(Node::new(vec![Part::Secret(name)], 0, charge))
        }

        Literal::Decimal(digits) => {
            let value = decimal::parse(digits).ok_or_else(|| wrong("a wrong Decimal"))?;

            Value::Decimal(Node::new(value, 0, Charge::new(meter, size_of::<Node<Decimal>>())))
        }
    })
}
