//! The target plugin for Krabb.
//!
//! Every key and rule here is from its documentation at <https://github.com/krabblab/krabb/tree/v0.1.4/krabb-docs>,
//! and where that leaves something open, from its source. All of it is for the version 0.1.4. What a later one
//! names differently is left out.

mod agents;
mod commands;
mod describe;
mod export;
mod install;
mod options;
mod places;
mod plugins;
mod settings;
mod takes;
mod whole;
mod write;

#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use keela_target::{
    Block, Description, Existing, Export, Proposal, Ran, Refused, Scope, Target, Took, serve,
};

struct Krabb;

impl Target for Krabb {
    fn describe(&self) -> Description {
        describe::description()
    }

    fn export(&self, scope: Scope, files: &[Existing]) -> Result<Export, String> {
        Ok(export::export(scope, files))
    }

    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        write::write(scope, blocks).map(commands::with)
    }

    fn took(&self, ran: &Ran) -> Result<Took, String> {
        takes::took(ran)
    }
}

fn main() -> ExitCode {
    match serve(&Krabb, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
