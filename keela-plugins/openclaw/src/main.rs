//! The target plugin for OpenClaw.
//!
//! Every file, key, and rule here is from its documentation at <https://docs.openclaw.ai>. Where that leaves something open, it is from
//! its source at <https://github.com/openclaw/openclaw>, in the version 2026.12.21. A comment names the page where one is not
//! obvious.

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

struct OpenClaw;

impl Target for OpenClaw {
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
    match serve(&OpenClaw, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
