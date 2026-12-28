//! The target plugin for Pi.
//!
//! Every file, key, and rule here is from its documentation at <https://docs.earendil.com/pi/latest>. Where that leaves something open, it
//! is from its source at <https://github.com/earendil-works/pi>, in the version 1.12.0. A comment names the page where one
//! is not obvious.

mod describe;
mod export;
mod install;
mod instructions;
mod options;
mod places;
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

struct Pi;

impl Target for Pi {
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
    match serve(&Pi, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
