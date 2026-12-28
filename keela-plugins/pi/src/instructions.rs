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
    let there = all.iter().filter_map(|path| files.iter().find(|file| file.path == *path));

    let mut each: Vec<&Existing> = Vec::new();

    for file in there {
        // On a disk that takes small and large letters for one, both names are the same file.
        let is_same = |other: &&Existing| {
            other.path.eq_ignore_ascii_case(&file.path) && other.text == file.text
        };

        if !each.iter().any(is_same) {
            each.push(file);
        }
    }

    let mut each = each.into_iter();

    (each.next(), each.collect())
}
