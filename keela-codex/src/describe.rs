//! What Codex has for the fields of Keela, and what only it has.

use keela_target::{Description, Feature, MovedBy, OptionField};

use crate::{hooks, install, options, places};

/// What a setup calls this target.
pub const NAME: &str = "codex";
/// What people call it.
pub const TITLE: &str = "Codex";

/// What Codex has something for.
///
/// These are left out, so that Keela says it when a setup has one: an agent has no tools, permissions, or hooks
/// of its own, and nothing holds a whole conversation to a list of tools. Codex also has
/// no permission for one path, command, or host that a setup could give without its rules, and those run what
/// they allow outside of the sandbox.
const FEATURES: [(&str, &[&str]); 5] = [
    ("agent", &["description", "instructions", "model", "skills", "mcp"]),
    ("setup", &["instructions", "model", "skills", "mcp", "hooks", "agents"]),
    ("skill", &["description", "instructions", "files"]),
    ("hook", &["on", "run", "tools", "timeout"]),
    ("mcp", &["run", "environment", "url", "headers"]),
];

pub fn description() -> Description {
    let words = |of: &str, field: &str| {
        let known = || hooks::TOOLS.iter().map(|(word, _)| (*word).to_owned()).collect();

        ((of, field) == ("hook", "tools")).then(known)
    };

    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(move |field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: words(of, field),
            scope: None,
        })
    });

    Description {
        name: NAME.to_owned(),
        title: TITLE.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: features.collect(),
        options: all_options(),
        places: places::written(),
        reads: places::read(),
        hiding: places::hiding(),
        locks: Vec::new(),
        programs: Vec::new(),
        takes: None,
        install: Some(install::install()),
        by_hand: None,
        moved_by: vec![MovedBy {
            variable: "CODEX_HOME".to_owned(),
            folder: ".codex".to_owned(),
            below: String::new(),
            files: Vec::new(),
        }],
    }
}

fn all_options() -> Vec<OptionField> {
    let of = |of: &'static str, all: &'static [options::Own]| {
        all.iter().map(move |own| own.describe(of))
    };

    of("setup", std::slice::from_ref(&options::PROFILE))
        .chain(of("setup", &options::SETTINGS))
        .chain(of("agent", &options::AGENT))
        .chain(of("skill", std::slice::from_ref(&options::IMPLICIT)))
        .chain(of("hook", &options::HOOK))
        .chain(of("mcp", &options::SERVER))
        .collect()
}
