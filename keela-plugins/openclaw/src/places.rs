//! Where OpenClaw keeps the setup of a person.
//!
//! See <https://docs.openclaw.ai/gateway/configuration> and <https://docs.openclaw.ai/concepts/agent-workspace>. Its folder can be
//! elsewhere, by `OPENCLAW_STATE_DIR` or a profile, and the workspace by a setting.

use keela_target::{Location, Scope};

pub const SETTINGS: &str = ".openclaw/openclaw.json";
pub const SKILLS: &str = ".openclaw/skills/";
pub const INSTRUCTIONS: &str = ".openclaw/workspace/AGENTS.md";

/// A folder of the workspace, so that the agent finds a file there by its short path.
pub const SCHEDULES: &str = ".openclaw/workspace/schedules/";

const HOOK: &str =
    "it is a program that OpenClaw loads, and a setup cannot hold it. Share it on its own";

const ELSEWHERE: &str =
    "a setup writes skills to `.openclaw/skills/`. Move it there, and export again";

/// What stays where it is, with the reason.
///
/// What the agent knows and remembers is not even looked at: `USER.md`, `MEMORY.md`, and `memory/`.
const LEFT: [(&str, &str); 6] = [
    (
        SCHEDULES,
        "the time and the place for the answer are in the database of OpenClaw. `openclaw automations list` shows them",
    ),
    (
        ".openclaw/workspace/SOUL.md",
        "it says who the agent is, and a setup only has instructions. Move the text to `AGENTS.md`, and export again",
    ),
    (".openclaw/workspace/skills/", ELSEWHERE),
    (".agents/skills/", ELSEWHERE),
    (".openclaw/hooks/", HOOK),
    (".openclaw/workspace/hooks/", HOOK),
];

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    [SETTINGS, SKILLS, INSTRUCTIONS, SCHEDULES].map(at_home).into()
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    let left = LEFT.iter().map(|(place, _)| at_home(place));

    [SETTINGS, SKILLS, INSTRUCTIONS].into_iter().map(at_home).chain(left).collect()
}

/// What stays where it is because no setup can hold it, and why: the file, or the whole folder of a skill or a hook.
pub fn stays(path: &str) -> Option<(&str, &'static str)> {
    let (place, why) = LEFT.iter().find(|(place, _)| path.starts_with(place))?;

    let end = path[place.len()..].find('/').map_or(path.len(), |end| place.len() + end + 1);

    Some((&path[..end], *why))
}

fn at_home(path: &str) -> Location {
    Location { scope: Scope::Home, path: path.to_owned() }
}
