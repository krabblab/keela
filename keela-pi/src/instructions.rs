//! The instructions in `AGENTS.md`, which other agents and people share.
//!
//! See <https://docs.earendil.com/pi/latest/configuration#context-files>. Pi takes in no other files that they name.

use keela_target::{Existing, Output, Scope, section};

use crate::places;

/// The section with the instructions of all setups. One file has only one.
pub fn write(scope: Scope, texts: &[String]) -> Result<Option<Output>, String> {
    let path = places::instructions(scope);
    let text = section::write(&path, texts)?;

    Ok(text.map(|text| Output::Section { path, text }))
}

/// The file that Pi reads, and those that it does not look at because of that.
pub fn chosen(scope: Scope, files: &[Existing]) -> (Option<&Existing>, Vec<&Existing>) {
    let all = places::all_instructions(scope);
    let mut there = all.iter().filter_map(|path| files.iter().find(|file| file.path == *path));

    (there.next(), there.collect())
}
