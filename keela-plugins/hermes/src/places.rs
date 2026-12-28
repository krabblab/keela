//! Where Hermes keeps the setup of a person.
//!
//! See <https://hermes-agent.nousresearch.com/docs/user-guide/configuration>. Its folder can be elsewhere, by
//! `HERMES_HOME`, and is so on Windows.

use keela_target::{Location, Lock, Scope};

pub const SETTINGS: &str = ".hermes/config.yaml";
pub const VARIABLES: &str = ".hermes/.env";
pub const SKILLS: &str = ".hermes/skills/";

/// Who the agent is, and what it always follows. A project has an `AGENTS.md` instead:
/// <https://hermes-agent.nousresearch.com/docs/user-guide/features/personality>.
pub const INSTRUCTIONS: &str = ".hermes/SOUL.md";

/// The definition of each job, and in the same record what became of it.
pub const JOBS: &str = ".hermes/cron/jobs.json";

/// What everybody holds who changes the jobs: `cron/jobs.py`.
const JOBS_LOCK: &str = ".hermes/cron/.jobs.lock";

/// What stays where it is, with the reason.
///
/// What the agent knows and remembers is not even looked at: `memories/`.
const LEFT: [(&str, &str); 1] = [(
    ".hermes/hooks/",
    "it is a program that Hermes loads, and a setup cannot hold it. Share it on its own",
)];

/// Everything that a setup can change.
pub fn written() -> Vec<Location> {
    [SETTINGS, VARIABLES, SKILLS, INSTRUCTIONS, JOBS].map(at_home).into()
}

/// Everything that an export looks at.
pub fn read() -> Vec<Location> {
    let left = LEFT.iter().map(|(place, _)| at_home(place));

    written().into_iter().chain(left).collect()
}

pub fn locks() -> Vec<Lock> {
    vec![Lock { scope: Scope::Home, path: JOBS.to_owned(), lock: JOBS_LOCK.to_owned() }]
}

/// What stays where it is because no setup can hold it, and why: the whole folder of a hook.
pub fn stays(path: &str) -> Option<(&str, &'static str)> {
    let (place, why) = LEFT.iter().find(|(place, _)| path.starts_with(place))?;

    let end = path[place.len()..].find('/').map_or(path.len(), |end| place.len() + end + 1);

    Some((&path[..end], *why))
}

fn at_home(path: &str) -> Location {
    Location { scope: Scope::Home, path: path.to_owned() }
}
