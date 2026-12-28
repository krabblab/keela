//! What OpenClaw has for the fields of Keela, and what only it has.

use keela_target::options::Owner;
use keela_target::{ByHand, Description, Feature, MovedBy, Scope};

use crate::{channels, options, places, schedules};

/// What a setup calls this target.
pub const NAME: &str = "openclaw";
/// What people call it.
pub const TITLE: &str = "OpenClaw";

pub static OPENCLAW: Owner = Owner { name: NAME, title: TITLE };

/// What OpenClaw has something for, always for a person: one Gateway answers for all of their chats, and there are no
/// settings for a project.
///
/// The rest is left out, so that Keela says it when a setup has one. A hook is a program that it loads. An agent is one
/// more assistant with a home of its own, and as soon as there are two, each channel has to say which one answers:
/// <https://docs.openclaw.ai/concepts/multi-agent>.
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
        locks: Vec::new(),
        programs: vec![schedules::PROGRAM.to_owned()],
        takes: None,
        install: None,
        by_hand: Some(ByHand {
            program: "openclaw".to_owned(),
            page: "https://docs.openclaw.ai/install".to_owned(),
            unix: "https://openclaw.ai/install.sh".to_owned(),
            windows: "https://openclaw.ai/install.ps1".to_owned(),
        }),
        moved_by: vec![
            MovedBy {
                variable: "OPENCLAW_STATE_DIR".to_owned(),
                folder: ".openclaw".to_owned(),
                below: String::new(),
                files: Vec::new(),
            },
            MovedBy {
                variable: "OPENCLAW_WORKSPACE_DIR".to_owned(),
                folder: ".openclaw/workspace".to_owned(),
                below: String::new(),
                files: Vec::new(),
            },
        ],
    }
}
