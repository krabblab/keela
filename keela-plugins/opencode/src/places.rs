//! Where OpenCode keeps its setup, for one project and for a person.
//!
//! The paths are the same on every system. On Windows, the home folder is `%USERPROFILE%`. See
//! <https://opencode.ai/docs/config#locations>.

use keela_target::{Location, Scope};

const CONFIG: &str = "opencode.json";
/// The same with another name. Where both say something, OpenCode takes what is in this one.
const COMMENTED: &str = "opencode.jsonc";

const AGENTS: &str = "agents/";
const SKILLS: &str = "skills/";
/// OpenCode has no folder for this, and reads what its configuration names.
const INSTRUCTIONS: &str = "instructions/";

const COMMAND: &str = "a setup has nothing for a command. Make a skill of it first";
const OLD: &str = "it is a folder of OpenCode 1. Move what is in it to `agents/` first";

const PLUGIN: &str =
    "it is a program that OpenCode loads, and a setup cannot hold it. Share it on its own";

/// What stays where it is in the folder of OpenCode, with the reason.
const LEFT: [(&str, &str); 9] = [
    ("agent/", OLD),
    ("mode/", OLD),
    ("modes/", OLD),
    ("command/", COMMAND),
    ("commands/", COMMAND),
    ("plugin/", PLUGIN),
    ("plugins/", PLUGIN),
    ("tool/", PLUGIN),
    ("tools/", PLUGIN),
];

/// The folder with everything of OpenCode. In a project, what is in there counts more than the `opencode.json` of the
/// project itself, so a setup never has to change that one.
pub fn folder(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => ".opencode/",
        Scope::Home => ".config/opencode/",
    }
}

fn inner(scope: Scope, name: &str) -> String {
    format!("{}{name}", folder(scope))
}

/// The configuration that a setup changes.
pub fn config(scope: Scope) -> String {
    inner(scope, CONFIG)
}

pub fn agents(scope: Scope) -> String {
    inner(scope, AGENTS)
}

pub fn skills(scope: Scope) -> String {
    inner(scope, SKILLS)
}

pub fn instructions(scope: Scope) -> String {
    inner(scope, INSTRUCTIONS)
}

/// The instructions that OpenCode finds by itself, and other agents too.
pub fn shared_instructions(scope: Scope) -> String {
    match scope {
        Scope::Project => "AGENTS.md".to_owned(),
        Scope::Home => inner(scope, "AGENTS.md"),
    }
}

/// Every configuration that OpenCode reads there, each before the one that counts more.
pub fn configs(scope: Scope) -> Vec<String> {
    let own = [CONFIG, COMMENTED].map(|name| inner(scope, name));

    match scope {
        Scope::Project => [CONFIG, COMMENTED].map(str::to_owned).into_iter().chain(own).collect(),
        Scope::Home => own.into(),
    }
}

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    each(|scope| vec![config(scope), agents(scope), skills(scope), instructions(scope)])
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    each(|scope| {
        let left = LEFT.iter().map(|(name, _)| inner(scope, name));
        let own = [agents(scope), skills(scope), instructions(scope), shared_instructions(scope)];

        configs(scope).into_iter().chain(own).chain(left).collect()
    })
}

/// Why a file stays where it is, when it is one that no setup can hold.
pub fn stays(scope: Scope, path: &str) -> Option<&'static str> {
    let name = path.strip_prefix(folder(scope))?;

    LEFT.iter().find(|(place, _)| name.starts_with(place)).map(|(_, why)| *why)
}

fn each(paths: impl Fn(Scope) -> Vec<String>) -> Vec<Location> {
    let of = |scope| paths(scope).into_iter().map(move |path| Location { scope, path });

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}
