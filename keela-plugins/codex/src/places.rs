//! Where Codex keeps its setup, for one project and for a person.
//!
//! The paths are the same on every system. On Windows, the home folder is `%USERPROFILE%`. See
//! <https://learn.chatgpt.com/docs/config-file/config-basic>.

use keela_target::{Hiding, Location, Scope};

pub const CONFIG: &str = ".codex/config.toml";
pub const AGENTS: &str = ".codex/agents/";
pub const SKILLS: &str = ".agents/skills/";
/// Hooks can also stand here. A setup writes them into the configuration, because Codex wants one of both.
pub const HOOKS: &str = ".codex/hooks.json";

const PROFILE_FOLDER: &str = ".codex/";
const PROFILE_END: &str = ".config.toml";

/// The profiles of a person. The folder itself also has keys and old conversations. See
/// <https://learn.chatgpt.com/docs/config-file/config-advanced#profiles>.
const PROFILES: &str = ".codex/*.config.toml";

/// Where Codex looked for skills before. See
/// <https://github.com/openai/codex/blob/main/codex-rs/ext/skills/src/loader/host_roots.rs>.
const OLD_SKILLS: &str = ".codex/skills/";

/// What stays where it is, with the reason.
const LEFT: [(&str, &str); 3] = [
    (
        ".codex/rules/",
        "it has rules for commands, and those run outside of the sandbox when a rule allows them. A setup has \
         nothing like it",
    ),
    (
        ".codex/hooks/",
        "a setup can run a script in a hook, and cannot hold it. Share it on its own",
    ),
    (
        OLD_SKILLS,
        "Codex still reads skills there, and a setup writes them to `.agents/skills/`. Move it there, and export \
         again",
    ),
];

/// The instructions, and the file that Codex reads instead of them when it is there.
pub fn instructions(scope: Scope) -> [&'static str; 2] {
    match scope {
        Scope::Project => ["AGENTS.md", "AGENTS.override.md"],
        Scope::Home => [".codex/AGENTS.md", ".codex/AGENTS.override.md"],
    }
}

/// In a project, Codex goes by the name alone. At home, it goes past an empty file.
pub fn hiding() -> Vec<Hiding> {
    let of = |(scope, why): (Scope, &str)| {
        let [hides, path] = instructions(scope).map(str::to_owned);

        Hiding { scope, path, hides, why: why.to_owned() }
    };

    [
        (Scope::Project, "Codex reads only that one in this folder, also when it is empty"),
        (Scope::Home, "Codex reads only that one, unless it is empty"),
    ]
    .map(of)
    .into()
}

pub fn profile(name: &str) -> String {
    format!("{PROFILE_FOLDER}{name}{PROFILE_END}")
}

/// The name of the profile that a file is.
pub fn profile_in(path: &str) -> Option<&str> {
    let name = path.strip_prefix(PROFILE_FOLDER)?.strip_suffix(PROFILE_END)?;

    (!name.is_empty() && !name.contains('/')).then_some(name)
}

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    each(|scope| {
        let [instructions, _] = instructions(scope);

        changed(scope).chain([instructions]).collect()
    })
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    each(|scope| {
        let left = LEFT.iter().map(|(path, _)| *path);

        changed(scope).chain(instructions(scope)).chain([HOOKS]).chain(left).collect()
    })
}

/// What stays where it is because no setup can hold it, and why: the file, or the whole folder of a skill.
pub fn stays(path: &str) -> Option<(&str, &'static str)> {
    let (place, why) = LEFT.iter().find(|(place, _)| path.starts_with(place))?;

    let end = path[place.len()..].find('/').filter(|_| *place == OLD_SKILLS);
    let what = end.map_or(path, |end| &path[..=place.len() + end]);

    // Codex keeps its own skills in `.system`, and writes them again.
    (what != format!("{OLD_SKILLS}.system/")).then_some((what, *why))
}

fn changed(scope: Scope) -> impl Iterator<Item = &'static str> {
    [CONFIG, AGENTS, SKILLS].into_iter().chain((scope == Scope::Home).then_some(PROFILES))
}

fn each(paths: impl Fn(Scope) -> Vec<&'static str>) -> Vec<Location> {
    let of = |scope| {
        let places = paths(scope).into_iter();

        places.map(move |path| Location { scope, path: path.to_owned() }).collect::<Vec<_>>()
    };

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}
