//! Works out the constants of a project: the setup it declares, and those that have no value.
//!
//! They run as the same code as in a program, with the same results. Only what they may take
//! differs: a stranger's setup is checked before anybody trusts it.

use std::collections::HashSet;
use std::io;

use keela_host::{Options, ProgramError};
use keela_syntax::{Code, Diagnostic, MAX_ERRORS, Span};

use keela_target::{
    Block, Description, Finding, Omission, Place, Value, Verified, verify, verify_for,
};

use keela_types::{Checked, Id, Problem, Type};
use wasmtime::{Engine, Module, OptLevel};

use crate::module::Program;
use crate::{CompileError, problem, too_large};

/// How many steps all constants of a project may take together, which is about a second.
const STEPS: u64 = 200_000_000;

/// How many bytes their values may take.
const MEMORY: usize = 256_000_000;

/// What a project declares, once everything in it is worked out.
#[derive(Debug, Default)]
pub struct Setup {
    /// What the main file offers with `pub`: agents, setups, skills, hooks, and MCP servers.
    pub blocks: Vec<Block>,
    /// The agents that the program can ask, each with the place where it first uses it.
    pub(crate) agents: Vec<(Block, (usize, Span))>,
    /// Where each part of them stands in the source.
    places: Vec<(usize, Span)>,
}

impl Setup {
    /// Compares it with what its targets have, and gives every mistake in the order of the source.
    pub fn verify(&self, targets: &[Description]) -> (Vec<Problem>, Vec<Omission>) {
        self.in_order(verify(&self.blocks, targets))
    }

    /// Compares all of it with one target, also what names other ones.
    pub fn verify_for(&self, target: &Description) -> (Vec<Problem>, Vec<Omission>) {
        self.in_order(verify_for(&self.blocks, target, None))
    }

    fn in_order(&self, found: Verified) -> (Vec<Problem>, Vec<Omission>) {
        (in_order(self.problems(found.mistakes)), found.omitted)
    }

    pub(crate) fn problems(&self, mistakes: Vec<Finding>) -> Vec<Problem> {
        let problems = mistakes.into_iter().filter_map(|mistake| {
            let (file, span) = self.place(mistake.place)?;
            let diagnostic = Diagnostic::new(Code::Setup, span, mistake.message);

            Some(Problem { file, diagnostic: diagnostic.with_help(mistake.help) })
        });

        problems.collect()
    }

    /// The file and the place in it that a part of the setup comes from.
    pub fn place(&self, place: Place) -> Option<(usize, Span)> {
        self.places.get(place.0 as usize).copied()
    }
}

/// As many problems as somebody reads, in the order of the source.
pub(crate) fn in_order(mut problems: Vec<Problem>) -> Vec<Problem> {
    problems.sort_by_key(|problem| (problem.file, problem.diagnostic.span.start));

    problems.truncate(MAX_ERRORS);
    problems
}

/// Works out every constant, and gives the first mistake that shows only then.
///
/// # Errors
///
/// Fails only because of a mistake in Keela.
pub fn evaluate(checked: &Checked<'_>) -> Result<Option<Problem>, CompileError> {
    setup(checked).map(Result::err)
}

/// Works out everything that a project declares, or gives the first mistake that shows only then.
///
/// # Errors
///
/// Fails only because of a mistake in Keela.
pub fn setup(checked: &Checked<'_>) -> Result<Result<Setup, Problem>, CompileError> {
    if checked.constants().is_empty() {
        return Ok(Ok(Setup::default()));
    }

    if let Some(id) = checked.constants().iter().find(|id| hides(checked, **id)) {
        return Ok(Err(hidden(checked, *id)));
    }

    let output = match Program::new(checked).finish(None) {
        Ok(output) => output,
        Err(part) => return Ok(Err(too_large(&part))),
    };

    let mut config = keela_host::config();

    // Each part runs once, so making it fast takes longer than running it.
    config.cranelift_opt_level(OptLevel::None);
    config.consume_fuel(true);

    let offered: Vec<_> =
        checked.constants().iter().copied().filter(|id| offers(checked, *id)).collect();

    let askable: Vec<_> = checked.askable().collect();
    let kept = offered.iter().chain(askable.iter().map(|(id, _)| id));

    let options = Options {
        memory: MEMORY,
        steps: Some(STEPS),
        output: Box::new(io::sink()),
        keep: kept.map(|id| output.constants[id]).collect(),
        ..Options::default()
    };

    let module = Engine::new(&config).and_then(|engine| Module::new(&engine, &output.wasm));
    let module = module.map_err(CompileError)?;

    let mut kept = match keela_host::execute(&module, output.image.clone(), &["start"], options) {
        Ok(usage) => usage.kept,

        Err(ProgramError::Stopped { stop, .. }) => {
            return match problem(&output, &stop) {
                Some(problem) => Ok(Err(problem)),
                None => Err(CompileError(wasmtime::Error::new(stop))),
            };
        }

        Err(error) => return Err(CompileError(wasmtime::Error::new(error))),
    };

    let mut agents = Vec::new();

    for ((id, place), value) in askable.into_iter().zip(kept.split_off(offered.len())) {
        let Some(value) = value else {
            return Ok(Err(too_much(checked, id)));
        };

        agents_in(value, &mut |agent| agents.push((agent, place)));
    }

    let mut offered: Vec<_> = offered.into_iter().zip(kept).collect();
    let mut blocks = Vec::new();

    offered.sort_by_key(|(id, _)| id.item);

    for (id, value) in offered {
        match value {
            Some(Value::Block(block)) => blocks.push(block),

            Some(Value::List(items)) => {
                blocks.extend(items.into_iter().filter_map(|item| match item {
                    Value::Block(block) => Some(block),
                    _ => None,
                }))
            }

            _ => return Ok(Err(too_much(checked, id))),
        }
    }

    Ok(Ok(Setup { blocks, agents, places: output.setup_places }))
}

/// Finds the agents that a program can take out of a value.
fn agents_in(value: Value, found: &mut impl FnMut(Block)) {
    match value {
        Value::Block(block) => found(block),
        Value::List(items) => items.into_iter().for_each(|item| agents_in(item, found)),
        Value::Map(items) => items.into_iter().for_each(|(_, item)| agents_in(item, found)),

        _ => {}
    }
}

/// Whether the main file offers this as a part of its setup.
fn offers(checked: &Checked<'_>, id: Id) -> bool {
    let is_part = match checked.value(id) {
        Type::Block(_) => true,
        Type::List(inner) => matches!(*inner, Type::Block(_)),
        _ => false,
    };

    is_part && id.file == 0 && checked.item(id).public
}

/// Whether the main file offers blocks in a way that nobody would find them.
fn hides(checked: &Checked<'_>, id: Id) -> bool {
    fn holds<'c>(checked: &'c Checked<'_>, of: &'c Type, seen: &mut HashSet<Id>) -> bool {
        match of {
            Type::Block(_) => true,

            // A record can have others of its own kind inside.
            Type::Record(id, _) => {
                seen.insert(*id) && checked.fields(*id).any(|(_, of)| holds(checked, of, seen))
            }

            _ => of.inside().is_some_and(|of| holds(checked, of, seen)),
        }
    }

    id.file == 0
        && checked.item(id).public
        && !offers(checked, id)
        && holds(checked, &checked.value(id), &mut HashSet::new())
}

fn hidden(checked: &Checked<'_>, id: Id) -> Problem {
    let diagnostic = Diagnostic::new(
        Code::Setup,
        checked.item(id).span,
        "a setup takes blocks and lists of them, and these are inside of something else",
    );

    let help = "Put them into one list, as in `pub const all = [...]`, or remove `pub`";

    Problem { file: id.file, diagnostic: diagnostic.with_help(help) }
}

fn too_much(checked: &Checked<'_>, id: Id) -> Problem {
    let diagnostic = Diagnostic::new(
        Code::TooMuch,
        checked.item(id).span,
        "this is too much for one setup, with everything in it",
    );

    let help = "Share less between its parts, or split it into several files";

    Problem { file: id.file, diagnostic: diagnostic.with_help(help) }
}
