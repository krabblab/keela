//! Skills, each in a folder of its own.
//!
//! See <https://docs.earendil.com/pi/latest/skills>.

use std::collections::BTreeMap;

use keela_target::skills::Skills;
use keela_target::values::part;
use keela_target::{Block, Existing, Output, Scope, Value, options};

use crate::describe::{NAME, TITLE};
use crate::options::SKILL;
use crate::places;

fn all(folder: &str) -> Skills<'_> {
    Skills {
        title: TITLE,
        folder,
        skipped: &["node_modules"],
        loaded: &[".pi", ".agents", ".claude", ".codex"],
    }
}

pub fn write(scope: Scope, skill: &Block) -> Result<Vec<Output>, String> {
    let own = options::write(scope, &SKILL, skill)?;

    let own = own.into_iter().map(|(key, value)| (key.join("."), value));

    all(&places::skills(scope)).write(skill, own.collect())
}

/// Reads one skill from all files in its folder, each with its path in there.
pub fn read(
    scope: Scope,
    name: &str,
    files: &BTreeMap<&str, &Existing>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let known = SKILL.map(|own| own.key);

    let own = |found: &Value| {
        let mut odd = Vec::new();
        let own = options::read(scope, &SKILL, found, &mut odd);

        // Without this, the model could use a skill that only people should start.
        if !odd.is_empty() {
            return Err(format!(
                "its `{}` is not `true` or `false`, so nobody can say who can use it",
                SKILL[0].key
            ));
        }

        Ok(part(NAME, own).into_iter().collect())
    };

    all(&places::skills(scope)).read(name, files, &known, own, left)
}
