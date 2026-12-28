//! Skills, each in a folder of its own.
//!
//! See <https://geminicli.com/docs/cli/creating-skills>.

use std::collections::BTreeMap;

use keela_target::skills::Skills;
use keela_target::values::get;
use keela_target::{Block, Existing, Output, Refused, Value};

use crate::describe::TITLE;
use crate::places::SKILLS;

const ALL: Skills = Skills {
    title: TITLE,
    folder: SKILLS,
    goes_by_field: true,
    skipped: &["node_modules"],
    loaded: &[".gemini", ".agents", ".claude", ".codex"],
};

pub fn write(skill: &Block) -> Result<Vec<Output>, Refused> {
    ALL.write(skill, Vec::new())
}

/// Reads one skill from all files in its folder, each with its path in there.
pub fn read(
    name: &str,
    files: &BTreeMap<&str, &Existing>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let own = |found: &Value| match get(found, "name").and_then(Value::as_text) {
        Some(_) => Ok(Vec::new()),
        None => Err("it has no `name`, so Gemini CLI skips it".to_owned()),
    };

    ALL.read(name, files, &[], own, left)
}
