//! Where Pi keeps its setup, for one project and for a person.
//!
//! See <https://docs.earendil.com/pi/latest/configuration>. The folder of a person can be elsewhere, by `PI_CODING_AGENT_DIR`.

use keela_target::{Hiding, Location, Scope};

const SETTINGS: &str = "settings.json";
const SERVERS: &str = "mcp.json";
const SKILLS: &str = "skills/";

/// The files with instructions, of which Pi reads the first one that is there. A setup writes to the second one.
const INSTRUCTIONS: [&str; 5] =
    ["AGENTS.override.md", "AGENTS.md", "AGENTS.MD", "CLAUDE.md", "CLAUDE.MD"];

const PROMPT: &str = "it takes the place of what Pi tells its model by itself, or adds to it, and a setup only has \
                      instructions. Move the text to `AGENTS.md`, and export again";

/// What stays where it is in the folder of Pi, with the reason.
const LEFT: [(&str, &str); 5] = [
    (
        "extensions/",
        "it is a program that Pi loads, and a setup cannot hold it. Share it on its own",
    ),
    ("prompts/", "a setup has nothing for a command. Make a skill of it first"),
    ("themes/", "a setup can name a theme, and cannot hold it. Share it on its own"),
    ("SYSTEM.md", PROMPT),
    ("APPEND_SYSTEM.md", PROMPT),
];

/// It is beside the folder of Pi, in a project and at home.
const SHARED_SKILLS: (&str, &str) = (
    ".agents/skills/",
    "other agents read it too, and a setup writes skills to the folder of Pi. Move it there, and export again",
);

/// The folder with everything of Pi.
fn folder(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => ".pi/",
        Scope::Home => ".pi/agent/",
    }
}

fn inner(scope: Scope, name: &str) -> String {
    format!("{}{name}", folder(scope))
}

pub fn settings(scope: Scope) -> String {
    inner(scope, SETTINGS)
}

pub fn servers(scope: Scope) -> String {
    inner(scope, SERVERS)
}

pub fn skills(scope: Scope) -> String {
    inner(scope, SKILLS)
}

/// All files with instructions, the one that counts most first. In a project, they are not in the folder of Pi.
pub fn all_instructions(scope: Scope) -> [String; 5] {
    INSTRUCTIONS.map(|name| match scope {
        Scope::Project => name.to_owned(),
        Scope::Home => inner(scope, name),
    })
}

/// The one that a setup writes to.
pub fn instructions(scope: Scope) -> String {
    let [_, path, ..] = all_instructions(scope);

    path
}

pub fn hiding() -> Vec<Hiding> {
    let of = |scope| {
        let [first, ours, _, other, _] = all_instructions(scope);

        [(first, ours.clone()), (ours, other)].map(|(path, hides)| {
            let why = "Pi reads only that one in this folder, also when it is empty".to_owned();

            Hiding { scope, path, hides, why }
        })
    };

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    each(|scope| vec![settings(scope), servers(scope), skills(scope), instructions(scope)])
}

/// Everything that an export looks at. It does not have `models.json` and `auth.json`, because both can hold keys.
pub fn read() -> Vec<Location> {
    each(|scope| {
        let left = LEFT.iter().map(|(name, _)| inner(scope, name));

        [settings(scope), servers(scope), skills(scope)]
            .into_iter()
            .chain(all_instructions(scope))
            .chain(left)
            .chain([SHARED_SKILLS.0.to_owned()])
            .collect()
    })
}

/// What stays where it is because no setup can hold it, and why: the file, or the whole folder of a skill.
pub fn stays(scope: Scope, path: &str) -> Option<(&str, &'static str)> {
    let (place, why) = SHARED_SKILLS;

    if let Some(rest) = path.strip_prefix(place) {
        return Some((rest.find('/').map_or(path, |end| &path[..=place.len() + end]), why));
    }

    let name = path.strip_prefix(folder(scope))?;
    let (_, why) = LEFT.iter().find(|(place, _)| name.starts_with(place))?;

    Some((path, *why))
}

fn each(paths: impl Fn(Scope) -> Vec<String>) -> Vec<Location> {
    let of = |scope| paths(scope).into_iter().map(move |path| Location { scope, path });

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}
