//! Where Claude Code keeps its setup, for one project and for a person.
//!
//! The paths are the same on every system. On Windows, the home folder is `%USERPROFILE%`. See
//! <https://code.claude.com/docs/en/claude-directory>.

use keela_target::{Location, Scope};

pub const SETTINGS: &str = ".claude/settings.json";
/// The settings of one person in a project, which Git should not have.
pub const LOCAL_SETTINGS: &str = ".claude/settings.local.json";
pub const AGENTS: &str = ".claude/agents/";
pub const SKILLS: &str = ".claude/skills/";
pub const RULES: &str = ".claude/rules/";

/// The instructions of a person, and one of the two places for those of a project.
pub const INNER_INSTRUCTIONS: &str = ".claude/CLAUDE.md";
pub const INSTRUCTIONS: &str = "CLAUDE.md";

/// What Claude Code also reads in a project, and what stays there, because it is not part of a setup that
/// somebody shares. Each has the reason.
const PROJECT_ONLY: [(&str, &str); 2] = [
    ("CLAUDE.local.md", "it is only for this person on this computer"),
    ("AGENTS.md", "other agents read it too, so it stays a file of its own"),
];

/// The same for a project and for a person.
const EVERYWHERE: [(&str, &str); 3] = [
    (".claude/commands/", "it is a command, the older form of a skill. Make a skill of it first"),
    (".claude/output-styles/", "a setup can choose an output style, and cannot hold one"),
    (
        ".claude/hooks/",
        "a setup can run a script in a hook, and cannot hold it. Share it on its own",
    ),
];

/// The file with the servers. The one at home is also where Claude Code keeps its own state.
pub fn servers(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => ".mcp.json",
        Scope::Home => ".claude.json",
    }
}

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    each([Scope::Project, Scope::Home].map(|scope| (scope, changed(scope))))
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    let places = [Scope::Project, Scope::Home].map(|scope| {
        let mut paths = changed(scope);

        paths.push(INNER_INSTRUCTIONS);
        paths.extend(left(scope).map(|(path, _)| path));

        if scope == Scope::Project {
            paths.push(INSTRUCTIONS);
        }

        (scope, paths)
    });

    each(places)
}

/// Why a file stays where it is, when it is one that no setup can hold.
pub fn stays(scope: Scope, path: &str) -> Option<&'static str> {
    let holds = |place: &str| path == place || place.ends_with('/') && path.starts_with(place);

    left(scope).find(|(place, _)| holds(place)).map(|(_, why)| why)
}

fn changed(scope: Scope) -> Vec<&'static str> {
    let mut paths = vec![SETTINGS, AGENTS, SKILLS, RULES, servers(scope)];

    if scope == Scope::Project {
        paths.push(LOCAL_SETTINGS);
    }

    paths
}

fn left(scope: Scope) -> impl Iterator<Item = (&'static str, &'static str)> {
    let more = if scope == Scope::Project { &PROJECT_ONLY[..] } else { &[] };

    EVERYWHERE.iter().chain(more).copied()
}

fn each(places: [(Scope, Vec<&str>); 2]) -> Vec<Location> {
    let of = |(scope, paths): (Scope, Vec<&str>)| {
        let places = paths.into_iter().map(|path| Location { scope, path: path.to_owned() });

        places.collect::<Vec<_>>()
    };

    places.into_iter().flat_map(of).collect()
}
