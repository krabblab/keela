//! Skills, each in a folder of its own.
//!
//! See <https://docs.openclaw.ai/tools/skills>.

use std::collections::BTreeMap;

use keela_target::skills::Skills;
use keela_target::values::part;
use keela_target::{Block, Existing, Output, Scope, Value, options};

use crate::describe::{NAME, TITLE};
use crate::options::SKILL;
use crate::places;

const ALL: Skills<'_> = Skills {
    title: TITLE,
    folder: places::SKILLS,
    goes_by_field: true,
    skipped: &["node_modules"],
    loaded: &[".agents", ".claude", ".codex", ".openclaw"],
};

pub fn write(skill: &Block) -> Result<Vec<Output>, String> {
    let own = options::write(Scope::Home, &SKILL, skill)?;

    let own = own.into_iter().map(|(key, value)| (key.join("."), value));

    ALL.write(skill, own.collect())
}

/// Reads one skill from all files in its folder, each with its path in there.
pub fn read(
    name: &str,
    files: &BTreeMap<&str, &Existing>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let known = SKILL.map(|own| own.key);

    let own = |found: &Value| {
        let mut odd = Vec::new();
        let own = options::read(Scope::Home, &SKILL, found, &mut odd);

        // Without this, the model could use a skill that only people should start.
        if let Some((key, _)) = odd.first() {
            return Err(format!(
                "its `{key}` is not `true` or `false`, so nobody can say who can use it"
            ));
        }

        Ok(part(NAME, own).into_iter().collect())
    };

    ALL.read(name, files, &known, own, left)
}
