//! The target plugin for Claude Code.
//!
//! Every file, key, and rule here is from its documentation at <https://code.claude.com/docs>. A comment
//! names the page where one is not obvious.

mod agents;
mod ask;
mod describe;
mod export;
mod hooks;
mod options;
mod places;
mod rules;
mod servers;
mod settings;
mod skills;
mod tools;
mod values;
mod write;

#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use keela_target::{
    Block, Call, Description, Existing, Export, Outcome, Proposal, Reply, Scope, Target, Task,
    serve,
};

struct ClaudeCode;

impl Target for ClaudeCode {
    fn describe(&self) -> Description {
        describe::description()
    }

    fn export(&self, scope: Scope, files: &[Existing]) -> Result<Export, String> {
        Ok(export::export(scope, files))
    }

    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Proposal, String> {
        write::write(scope, blocks).map(Proposal::from)
    }

    fn ask(&self, task: &Task) -> Result<Call, String> {
        ask::ask(task)
    }

    fn answer(&self, outcome: &Outcome) -> Result<Reply, String> {
        ask::answer(outcome)
    }
}

fn main() -> ExitCode {
    match serve(&ClaudeCode, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
