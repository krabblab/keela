//! What Gemini CLI has for the fields of Keela, and what only it has.

use keela_target::options::Owner;
use keela_target::{Description, Feature, MovedBy, Scope};

use crate::{install, options, places};

/// What a setup calls this target.
pub const NAME: &str = "gemini_cli";
/// What people call it.
pub const TITLE: &str = "Gemini CLI";

pub static GEMINI_CLI: Owner = Owner { name: NAME, title: TITLE };

/// What Gemini CLI has something for.
///
/// These are left out, so that Keela says it when a setup has one: a subagent cannot start another one, and no rule can
/// hold a path or a host for sure. It takes a path as the model writes it, a search shows what is in any file, and a
/// page is fetched from an address somewhere in a text.
const FEATURES: [(&str, &[&str]); 5] = [
    ("agent", &["description", "instructions", "model", "tools", "skills", "mcp"]),
    ("setup", &["instructions", "model", "skills", "mcp", "hooks", "agents"]),
    ("skill", &["description", "instructions", "files"]),
    ("mcp", &["run", "environment", "url", "headers"]),
    ("hook", &["on", "run", "tools", "timeout"]),
];

/// It reads no rules of a project. See <https://github.com/google-gemini/gemini-cli/issues/18186>.
const AT_HOME: [(&str, &[&str]); 3] =
    [("setup.allow", &["run"]), ("setup.confirm", &["run"]), ("setup.deny", &["run"])];

pub fn description() -> Description {
    let features = |all: &[(&str, &[&str])], scope: Option<Scope>| {
        let of = |(of, fields): &(&str, &[&str])| {
            let feature = |field: &&str| Feature {
                of: (*of).to_owned(),
                field: (*field).to_owned(),
                words: None,
                scope,
            };

            fields.iter().map(feature).collect::<Vec<_>>()
        };

        all.iter().flat_map(of).collect::<Vec<_>>()
    };

    Description {
        name: NAME.to_owned(),
        title: TITLE.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: [features(&FEATURES, None), features(&AT_HOME, Some(Scope::Home))].concat(),
        options: options::all(),
        places: places::written(),
        reads: places::read(),
        hiding: Vec::new(),
        locks: Vec::new(),
        programs: Vec::new(),
        takes: None,
        install: Some(install::install()),
        by_hand: None,
        moved_by: vec![MovedBy {
            variable: "GEMINI_CLI_HOME".to_owned(),
            folder: ".gemini".to_owned(),
            below: ".gemini".to_owned(),
            files: Vec::new(),
        }],
    }
}
