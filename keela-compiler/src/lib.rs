//! Compilation of checked Keela programs to WebAssembly, and from there to native code.
//!
//! Takes only what `keela-types` accepted, so it reports a mistake in someone's source only when
//! that takes running a part of it: a constant that cannot be worked out.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "WebAssembly counts in 32 bits, and the limits on a source stay far below them"
)]

mod agents;
mod arithmetic;
mod evaluate;
mod function;
mod module;
mod operations;
mod places;
mod representation;
mod units;
mod write;

use keela_host::{Image, Options, Permissions, ProgramError, Stop, System, Usage, Why};
use keela_syntax::tree::ItemKind;
use keela_syntax::{Code, Diagnostic, Span};
use keela_types::{Checked, Id, Meaning, Problem};
use wasmtime::{Engine, Module};

pub use agents::Grants;
pub use evaluate::{Setup, evaluate, setup};

use module::{Output, Program, TooLarge};

#[derive(Debug, thiserror::Error)]
#[error("Keela produced code it could not compile. Please report this: {0:#}")]
pub struct CompileError(wasmtime::Error);

/// A program in WebAssembly, which is the same on every system.
pub struct Compiled(Output);

/// A program in native code for this system.
pub struct Native {
    module: Module,
    image: Image,
}

/// Compiles a program that begins with `fn main()` of its main file.
///
/// # Errors
///
/// Fails when nothing can begin the program, and when a part of it is too large.
pub fn compile(checked: &Checked<'_>) -> Result<Compiled, Problem> {
    let main = beginning(checked)?;

    Program::new(checked).finish(Some(main)).map(Compiled).map_err(|part| too_large(&part))
}

/// Whether the main file has a `main`, so that it is a program.
pub fn is_program(checked: &Checked<'_>) -> bool {
    matches!(
        checked.meaning(0, "main"),
        Some(Meaning::Item(id))
            if id.file == 0 && matches!(checked.item(id).kind, ItemKind::Function(_))
    )
}

fn beginning(checked: &Checked<'_>) -> Result<Id, Problem> {
    let problem = |span, message: &str, help: &str| Problem {
        file: 0,
        diagnostic: Diagnostic::new(Code::Start, span, message).with_help(help),
    };

    let main = match checked.meaning(0, "main") {
        Some(Meaning::Item(id)) if id.file == 0 => match &checked.item(id).kind {
            ItemKind::Function(function) => Some((id, function)),
            _ => None,
        },

        _ => None,
    };

    let Some((id, function)) = main else {
        return Err(problem(
            Span::new(0, 0),
            "nothing here says where the program begins",
            "Write it, as in `fn main() { ... }`",
        ));
    };

    match function.parameters.iter().find(|slot| slot.default.is_none()) {
        None => Ok(id),

        Some(slot) => Err(problem(
            slot.name.span,
            "nobody gives `main` a value",
            "Remove it, or give it a default",
        )),
    }
}

impl Compiled {
    /// Everything that decides what the program does. Two programs with the same bytes are the same.
    pub fn bytes(&self) -> Vec<u8> {
        self.0.image.join(&self.0.wasm)
    }

    /// What the program asks for, and gets when somebody runs it.
    pub fn permissions(&self) -> &Permissions {
        &self.0.image.permissions
    }

    /// Says what a person learns about the agents that the program asks. It may do nothing more with any agent.
    pub fn show(&mut self, agents: Grants) {
        self.0.image.permissions.agents = agents;
    }

    /// Compiles the program for this system.
    ///
    /// # Errors
    ///
    /// Fails only because of a mistake in Keela.
    pub fn native(&self) -> Result<Native, CompileError> {
        let module = engine(&target_lexicon::HOST.to_string())
            .and_then(|engine| Module::new(&engine, &self.0.wasm));

        Ok(Native { module: module.map_err(CompileError)?, image: self.0.image.clone() })
    }

    /// Compiles the program for any system, into one piece that its runtime can run.
    ///
    /// # Errors
    ///
    /// Fails only because of a mistake in Keela.
    pub fn build(&self, system: &System) -> Result<Vec<u8>, CompileError> {
        engine(system.triple)
            .and_then(|engine| engine.precompile_module(&self.0.wasm))
            .map(|native| self.0.image.join(&native))
            .map_err(CompileError)
    }

    /// The mistake in the source that ended the program, if it was one.
    pub fn problem(&self, stop: &Stop) -> Option<Problem> {
        problem(&self.0, stop)
    }
}

impl Native {
    /// The program in one piece, for a file that `keela_host::run` runs later.
    ///
    /// # Errors
    ///
    /// Fails only because of a mistake in Keela.
    pub fn bytes(&self) -> Result<Vec<u8>, CompileError> {
        self.module.serialize().map(|native| self.image.join(&native)).map_err(CompileError)
    }

    /// Runs the program.
    ///
    /// # Errors
    ///
    /// Fails when the program ends with a failure.
    pub fn run(self, options: Options) -> Result<Usage, ProgramError> {
        keela_host::run_module(&self.module, self.image, options)
    }
}

fn problem(output: &Output, stop: &Stop) -> Option<Problem> {
    let mut place = stop.mark.and_then(|mark| output.marks[mark]);

    let code = match &stop.why {
        Why::DividedByZero | Why::TooLarge | Why::TooManyDigits => Code::Calculation,
        Why::NotMoreThanNothing { .. } => Code::Setup,
        Why::TooManySteps => Code::Endless,
        Why::TooMuchMemory(_) | Why::TooDeep | Why::TooManyCalls => Code::Memory,

        Why::Failed { place: named, .. } => {
            place = output.named.get(named).copied();

            Code::Failure
        }

        Why::Unread | Why::Output(_) | Why::Interrupted | Why::Internal(_) => return None,
    };

    let (file, span) = place?;
    let mut diagnostic = Diagnostic::new(code, span, stop.why.message());

    diagnostic.help = stop.why.help().map(str::to_owned);

    Some(Problem { file, diagnostic })
}

fn too_large(TooLarge(file, span): &TooLarge) -> Problem {
    let diagnostic = Diagnostic::new(Code::TooMuch, *span, "this needs more code than fits")
        .with_help("Split it into smaller functions, and records into smaller ones");

    Problem { file: *file, diagnostic }
}

fn engine(triple: &str) -> wasmtime::Result<Engine> {
    let mut config = keela_host::config();

    // Naming the target, even this one, keeps the features of this processor out of the program,
    // which would otherwise refuse to run on an older one.
    config.target(triple)?;

    Engine::new(&config)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};

    use keela_host::SYSTEMS;
    use keela_types::{Project, checked};

    use super::*;

    /// Everything that decides whether native code from one engine loads into another.
    fn compatibility(engine: &Engine) -> u64 {
        let mut hasher = DefaultHasher::new();

        engine.precompile_compatibility_hash().hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn a_program_does_not_depend_on_the_processor_that_built_it() {
        let inferred = Engine::new(&keela_host::config()).unwrap();

        // Both processors that Keela supports have optional features on every current machine, so
        // equal settings would mean that this one's leaked into the program.

        let named = engine(&target_lexicon::HOST.to_string()).unwrap();

        assert_ne!(compatibility(&named), compatibility(&inferred));
    }

    #[test]
    fn the_same_program_always_gives_the_same_code() {
        let files = HashMap::from([(
            "main".to_owned(),
            include_str!("../../keela-host/tests/programs/everything.keela").to_owned(),
        )]);

        let build = || {
            let project = Project::load(&files, "main").unwrap();
            let checked = checked(&project).unwrap();
            let compiled = compile(&checked).unwrap();

            (compiled.bytes(), compiled.native().unwrap().bytes().unwrap())
        };

        assert!(build() == build());
    }

    #[test]
    fn a_program_can_be_built_for_every_system() {
        let files = HashMap::from([("main".to_owned(), "fn main() { print(1) }\n".to_owned())]);
        let project = Project::load(&files, "main").unwrap();
        let compiled = compile(&checked(&project).unwrap()).unwrap();

        for system in &SYSTEMS {
            let program = compiled.build(system).unwrap();

            // The engine writes there which system it is for, and refuses to load it on another.
            let is_for =
                |triple: &str| program.windows(triple.len()).any(|part| part == triple.as_bytes());

            let named: Vec<_> = SYSTEMS
                .iter()
                .filter(|system| is_for(system.triple))
                .map(|system| system.name)
                .collect();

            assert_eq!(named, [system.name]);
        }
    }

    #[test]
    fn code_it_cannot_compile_asks_for_a_report_and_gives_the_reason() {
        let output = Output {
            wasm: b"\0asm wrong".to_vec(),
            image: Image::default(),
            marks: Vec::new(),
            named: HashMap::new(),
            constants: HashMap::new(),
            setup_places: Vec::new(),
        };

        let Err(error) = Compiled(output).native() else {
            panic!("this is no program");
        };

        let error = error.to_string();

        assert!(error.starts_with("Keela produced code it could not compile."), "{error}");
        assert!(error.contains("version"), "{error}");
    }
}
