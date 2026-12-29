//! What OpenCode has for the fields of Keela, and what only it has.

use keela_target::options::Owner;
use keela_target::{Description, Feature, MovedBy};

use crate::{install, options, places};

/// What a setup calls this target.
pub const NAME: &str = "opencode";
/// What people call it.
pub const TITLE: &str = "OpenCode";

pub static OPENCODE: Owner = Owner { name: NAME, title: TITLE };

/// What OpenCode has something for.
///
/// These are left out, so that Keela says it when a setup has one: it only runs programs of its own kind when
/// something happens, and nothing holds a whole conversation to a list of tools.
const FEATURES: [(&str, &[&str]); 7] = [
    ("agent", &["description", "instructions", "model", "tools", "skills", "mcp", "agents"]),
    ("setup", &["instructions", "model", "skills", "mcp", "agents"]),
    ("setup.allow", &["read", "write", "run", "connect"]),
    ("setup.confirm", &["read", "write", "run", "connect"]),
    ("setup.deny", &["read", "write", "run", "connect"]),
    ("skill", &["description", "instructions", "files"]),
    ("mcp", &["run", "environment", "url", "headers"]),
];

pub fn description() -> Description {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(|field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: None,
            scope: None,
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
        // One `opencode.jsonc` beside the other file adds to it, and hides nothing.
        hiding: Vec::new(),
        locks: Vec::new(),
        programs: Vec::new(),
        takes: None,
        install: Some(install::install()),
        by_hand: None,
        moved_by: vec![MovedBy {
            variable: "XDG_CONFIG_HOME".to_owned(),
            folder: ".config/opencode".to_owned(),
            below: "opencode".to_owned(),
            files: Vec::new(),
        }],
    }
}
