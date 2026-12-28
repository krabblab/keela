//! The target plugin for OpenCode.
//!
//! Every file, key, and rule here is from its documentation at <https://opencode.ai/docs>. Where that leaves
//! something open, it is from its source at <https://github.com/anomalyco/opencode>, in the version 2.6.7. A comment
//! names the page where one is not obvious.

mod agents;
mod config;
mod describe;
mod export;
mod install;
mod instructions;
mod options;
mod places;
mod rules;
mod servers;
mod settings;
mod skills;
mod write;

#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use keela_target::{Block, Description, Existing, Export, Proposal, Refused, Scope, Target, serve};

struct OpenCode;

impl Target for OpenCode {
    fn describe(&self) -> Description {
        describe::description()
    }

    fn export(&self, scope: Scope, files: &[Existing]) -> Result<Export, String> {
        Ok(export::export(scope, files))
    }

    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        write::write(scope, blocks).map(Proposal::from)
    }
}

fn main() -> ExitCode {
    match serve(&OpenCode, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
