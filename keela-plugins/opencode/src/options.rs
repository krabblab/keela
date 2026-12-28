//! What only OpenCode has, as options.
//!
//! The names here are those of OpenCode, unless a shorter one says more. An option without a key is written by the
//! module for its place.

use keela_target::OptionField;
use keela_target::options::{Limit, Own, Takes};

use crate::describe::OPENCODE;

/// What happens when no rule says anything. OpenCode allows it.
pub const OTHERWISE: Own = own(
    "otherwise",
    "",
    Takes::Choice(&["ask", "deny"]),
    "What happens with everything that no rule is about. Without it, OpenCode allows it",
)
.limit(Limit::Any);

/// Rules as they are, for what the shared fields cannot say.
pub const RULES: Own = own(
    "rules",
    "",
    Takes::List,
    "Rules as OpenCode has them, as in \"ask shell git push *\". The last one that fits counts, and what the setup \
     allows, confirms, and denies comes after them",
).limit(Limit::Words(&["ask", "deny"]))
.example("ask shell git push *");

/// Settings with one value: <https://opencode.ai/docs/config#schema>.
pub const SETTINGS: [Own; 4] = [
    own(
        "default_agent",
        "default_agent",
        Takes::Text,
        "The name of the agent that a conversation begins with",
    ),
    own(
        "share",
        "share",
        Takes::Choice(&["manual", "auto", "disabled"]),
        "Whether conversations can get a public address: when somebody asks for it, always, or never",
    ).limit(Limit::Words(&["disabled"]))
    .risky(&["auto"], "every conversation there would get a public address"),
    own(
        "snapshots",
        "snapshots",
        Takes::Bool,
        "Whether it keeps copies of the files, to undo what it did",
    ),
    own(
        "automations",
        "automations",
        Takes::Bool,
        "Whether it can work at set times, without anybody there",
    ).limit(Limit::Words(&["false"])),
];

/// See <https://opencode.ai/docs/agents#modes>. Without one, OpenCode takes an agent for one that people talk to.
pub const MODE: Own = own(
    "mode",
    "",
    Takes::Choice(&["primary", "all", "subagent"]),
    "Whether people talk to it, other agents start it, or both. Without it, other agents start it",
);

pub const AGENT_RULES: Own = own(
    "rules",
    "",
    Takes::List,
    "Rules that are only for this agent, as in \"deny edit *\". They come after all others",
)
.limit(Limit::Words(&["ask", "deny"]))
.example("deny edit *");

/// The fields of an agent: <https://opencode.ai/docs/agents#options>.
pub const AGENT: [Own; 3] = [
    own("steps", "steps", Takes::Int, "How many steps it can take"),
    own("hidden", "hidden", Takes::Bool, "Whether the lists for people leave it out"),
    own("color", "color", Takes::Text, "Its color, as in #ff8800").example("#ff8800"),
];

/// See <https://opencode.ai/docs/skills#frontmatter>.
pub const SKILL: [Own; 1] = [own(
    "disable_model_invocation",
    "disable-model-invocation",
    Takes::Bool,
    "Whether it is left out of what the model can choose from",
)
.limit(Limit::Words(&["true"]))];

/// See <https://opencode.ai/docs/mcp-servers>.
pub const SERVER: [Own; 2] = [
    own("disabled", "disabled", Takes::Bool, "Whether it is only there, and not in use")
        .limit(Limit::Words(&["true"])),
    own(
        "codemode",
        "codemode",
        Takes::Bool,
        "Whether the model reaches its tools from programs that it writes, instead of one by one",
    ),
];

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&OPENCODE, name, key, takes, note)
}

/// All of them, for one kind of block after another.
pub fn all() -> Vec<OptionField> {
    let of = |of: &'static str, all: &'static [Own]| all.iter().map(move |own| own.describe(of));

    of("setup", &[OTHERWISE, RULES])
        .chain(of("setup", &SETTINGS))
        .chain(of("agent", &[MODE, AGENT_RULES]))
        .chain(of("agent", &AGENT))
        .chain(of("skill", &SKILL))
        .chain(of("mcp", &SERVER))
        .collect()
}
