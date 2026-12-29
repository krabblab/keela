//! The target plugin for Hermes.
//!
//! Every file, key, and rule here is from its documentation at <https://hermes-agent.nousresearch.com/docs>. Where that
//! leaves something open, it is from its source at <https://github.com/NousResearch/hermes-agent>, in the version 1.1.1. A
//! comment names the page or the file where one is not obvious.

mod channels;
mod describe;
mod export;
mod options;
mod places;
mod schedules;
mod servers;
mod settings;
mod skills;
mod variables;
mod write;

#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use keela_target::{Block, Description, Existing, Export, Proposal, Refused, Scope, Target, serve};

struct Hermes;

impl Target for Hermes {
    fn describe(&self) -> Description {
        describe::description()
    }

    fn export(&self, _scope: Scope, files: &[Existing]) -> Result<Export, String> {
        Ok(export::export(files))
    }

    fn write(&self, _scope: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        write::write(blocks)
    }
}

fn main() -> ExitCode {
    match serve(&Hermes, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
