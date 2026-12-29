//! Skills, each in a folder of its own.
//!
//! See <https://opencode.ai/docs/skills>.

use std::collections::BTreeMap;

use keela_target::skills::Skills;
use keela_target::values::{get, part};
use keela_target::{Block, Existing, Output, Refused, Scope, Value, options};

use crate::describe::{NAME, TITLE};
use crate::options::SKILL;
use crate::places;

/// The other key that says whether the model can choose it, and that counts more.
const METADATA: &str = "metadata";
const AUTOINVOKE: &str = "opencode/autoinvoke";

fn all(folder: &str) -> Skills<'_> {
    Skills {
        title: TITLE,
        folder,
        goes_by_field: false,
        skipped: &["node_modules", "venv"],
        loaded: &[".opencode", ".codex-plugin", ".claude-plugin", ".codex", ".agents", ".claude"],
    }
}

pub fn write(scope: Scope, skill: &Block) -> Result<Vec<Output>, Refused> {
    let own = options::write(&SKILL, skill)?;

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
        let is_hidden = get(found, METADATA).is_some_and(|more| get(more, AUTOINVOKE).is_some());

        // Without this, the model could use a skill that only people should start.
        if is_hidden || !odd.is_empty() {
            return Err(format!(
                "it says who can use it in a way that a setup cannot show. Write `{}: true` instead, or take it out",
                SKILL[0].key
            ));
        }

        Ok(part(NAME, own).into_iter().collect())
    };

    all(&places::skills(scope)).read(name, files, &known, own, left)
}
