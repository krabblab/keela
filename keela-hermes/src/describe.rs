//! What Hermes has for the fields of Keela, and what only it has.

use keela_target::options::Owner;
use keela_target::{ByHand, Description, Feature, MovedBy, Scope};

use crate::{channels, options, places};

/// What a setup calls this target.
pub const NAME: &str = "hermes";
/// What people call it.
pub const TITLE: &str = "Hermes";

pub static HERMES: Owner = Owner { name: NAME, title: TITLE };

/// The program whose commands are left to a person.
pub const PROGRAM: &str = "hermes";

/// What Hermes has something for, always for a person: one Gateway answers for all of their chats, and a project only has
/// instructions, which every agent reads from its `AGENTS.md`.
///
/// The rest is left out, so that Keela says it when a setup has one. A hook is a program that it loads, and an agent is one
/// that it starts by itself, or a profile with a home of its own.
const FEATURES: [(&str, &[&str]); 5] = [
    ("setup", &["instructions", "model", "skills", "mcp", "channels", "schedules", "memory"]),
    ("skill", &["description", "instructions", "files"]),
    ("mcp", &["run", "environment", "url", "headers"]),
    ("channel", &["platform", "token", "people", "groups", "mention"]),
    ("schedule", &["cron", "instructions", "timezone", "channels", "to"]),
];

pub fn description() -> Description {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(|field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: (*field == "platform").then(channels::platforms),
            scope: Some(Scope::Home),
        })
    });

    Description {
        name: NAME.to_owned(),
        title: TITLE.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: features.collect(),
        options: options::all(),
        places: places::written(),
        reads: places::read(),
        hiding: Vec::new(),
        locks: places::locks(),
        programs: vec![PROGRAM.to_owned()],
        takes: None,
        install: None,
        by_hand: Some(ByHand {
            program: "hermes".to_owned(),
            // As in <https://github.com/NousResearch/hermes-agent#readme>.
            page: "https://hermesagent.com/docs/getting-started/installation".to_owned(),
            unix: "https://hermesagent.com/install.sh".to_owned(),
            windows: "https://hermesagent.com/install.ps1".to_owned(),
        }),
        moved_by: vec![MovedBy {
            variable: "HERMES_HOME".to_owned(),
            folder: ".hermes".to_owned(),
            below: String::new(),
            files: Vec::new(),
        }],
    }
}
