//! Where Gemini CLI keeps its setup, for one project and for a person.
//!
//! See <https://geminicli.com/docs/reference/configuration#settings-files>.

use keela_target::{Location, Scope};

pub const SETTINGS: &str = ".gemini/settings.json";
pub const AGENTS: &str = ".gemini/agents/";
pub const SKILLS: &str = ".gemini/skills/";
/// Every file in there counts, and this one is only for setups.
pub const POLICIES: &str = ".gemini/policies/";
pub const POLICY: &str = ".gemini/policies/keela.toml";

/// What stays where it is, with the reason.
const LEFT: [(&str, &str); 3] = [
    (".gemini/commands/", "a setup has nothing for a command. Make a skill of it first"),
    (
        ".gemini/hooks/",
        "a setup can run a script in a hook, and cannot hold it. Share it on its own",
    ),
    (
        ".agents/skills/",
        "other agents read it too, and a setup writes skills to `.gemini/skills/`. Move it there, and export again",
    ),
];

pub fn instructions(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "GEMINI.md",
        Scope::Home => ".gemini/GEMINI.md",
    }
}

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    each(|scope| {
        let rules = (scope == Scope::Home).then_some(POLICY);

        [SETTINGS, AGENTS, SKILLS, instructions(scope)].into_iter().chain(rules).collect()
    })
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    each(|scope| {
        let left = LEFT.iter().map(|(path, _)| *path);

        [SETTINGS, AGENTS, SKILLS, instructions(scope), POLICIES].into_iter().chain(left).collect()
    })
}

/// What stays where it is because no setup can hold it, and why: the file, or the whole folder of a skill.
pub fn stays(scope: Scope, path: &str) -> Option<(&str, &'static str)> {
    if scope == Scope::Project && path.starts_with(POLICIES) {
        return Some((path, "Gemini CLI reads no rules of a project, so it does nothing there"));
    }

    let (place, why) = LEFT.iter().find(|(place, _)| path.starts_with(place))?;

    let is_folder = place.ends_with("skills/");
    let end = path[place.len()..].find('/').filter(|_| is_folder);

    Some((end.map_or(path, |end| &path[..=place.len() + end]), *why))
}

fn each(paths: impl Fn(Scope) -> Vec<&'static str>) -> Vec<Location> {
    let of = |scope| {
        let places = paths(scope).into_iter();

        places.map(move |path| Location { scope, path: path.to_owned() }).collect::<Vec<_>>()
    };

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}
