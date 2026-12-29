//! What Pi has for the fields of Keela, and what only it has.

use keela_target::options::Owner;
use keela_target::{Description, Feature, MovedBy};

use crate::{install, options, places};

/// What a setup calls this target.
pub const NAME: &str = "pi";
/// What people call it.
pub const TITLE: &str = "Pi";

pub static PI: Owner = Owner { name: NAME, title: TITLE };

/// What Pi has something for.
///
/// The rest is left out, so that Keela says it when a setup has one. Pi asks nobody before it does something, and has no
/// agents and no hooks: <https://docs.earendil.com/pi/latest/security>. Whoever wants them loads a program into it, an extension.
const FEATURES: [(&str, &[&str]); 3] = [
    ("setup", &["instructions", "model", "skills", "mcp"]),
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
        hiding: places::hiding(),
        locks: Vec::new(),
        programs: Vec::new(),
        takes: None,
        install: Some(install::install()),
        by_hand: None,
        moved_by: vec![MovedBy {
            variable: "PI_CODING_AGENT_DIR".to_owned(),
            folder: ".pi/agent".to_owned(),
            below: String::new(),
            files: Vec::new(),
        }],
    }
}
