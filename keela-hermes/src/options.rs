//! What only Hermes has, as options that go into one place each.
//!
//! The names are those of Hermes, unless a shorter or clearer one says more.

use keela_target::OptionField;
pub use keela_target::options::Own;
use keela_target::options::{Limit, Takes};

use crate::describe::HERMES;

/// Settings with one value: <https://hermes-agent.nousresearch.com/docs/user-guide/configuration>.
pub const SETTINGS: [Own; 8] = [
    own(
        "provider",
        "model.provider",
        Takes::Text,
        "Who runs the model, such as `openrouter` or `anthropic`. Without it, Hermes finds out by the keys that it has",
    )
    .example("openrouter"),
    own(
        "reasoning_effort",
        "agent.reasoning_effort",
        Takes::Choice(&["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"]),
        "How much a model thinks before it answers",
    ),
    own(
        "disabled_toolsets",
        "agent.disabled_toolsets",
        Takes::List,
        "Groups of tools that it never has, such as `terminal` or `browser`",
    ).limit(Limit::NotEmpty)
    .example("browser"),
    own(
        "approvals",
        "approvals.mode",
        Takes::Choice(&["manual", "smart", "off"]),
        "What happens with a command that looks dangerous: a person decides, a model does and asks when it is not sure, or nobody. Without it, `smart`",
    ).limit(Limit::Words(&["manual"])),
    own(
        "denied_commands",
        "approvals.deny",
        Takes::List,
        "Commands that never run, also when somebody agrees. A `*` stands for anything",
    ).limit(Limit::NotEmpty)
    .example("git push --force*"),
    own(
        "memory_approval",
        "memory.write_approval",
        Takes::Bool,
        "Whether it asks before it remembers something. Without it, no",
    ).limit(Limit::Words(&["true"])),
    own(
        "timezone",
        "timezone",
        Takes::Text,
        "Where you are, so that it knows your time, such as `Europe/Rome`",
    )
    .example("Europe/Rome"),
    own(
        "max_turns",
        "agent.max_turns",
        Takes::Int,
        "How many steps it can take before it has to answer. Without it, as many as it needs",
    ),
];

/// See <https://hermes-agent.nousresearch.com/docs/user-guide/features/skills#skillmd-format>.
pub const SKILL: [Own; 1] = [own(
    "platforms",
    "platforms",
    Takes::List,
    "The only systems where it is there, of `macos`, `linux`, and `windows`",
)
.example("linux")];

/// The parts of a server with one value: <https://hermes-agent.nousresearch.com/docs/reference/mcp-config-reference>.
pub const SERVER: [Own; 5] = [
    own("enabled", "enabled", Takes::Bool, "Whether Hermes uses it. Without it, yes")
        .limit(Limit::Words(&["false"])),
    TOOLS,
    HIDDEN_TOOLS,
    own("timeout", "timeout", Takes::Int, "How many seconds a tool of it has to answer"),
    own(
        "trust",
        "trust",
        Takes::Choice(&["full", "untrusted"]),
        "With `untrusted`, a person agrees to each use of a tool. Without it, `full`",
    )
    .limit(Limit::Words(&["untrusted"])),
];

pub const TOOLS: Own = own(
    "tools",
    "tools.include",
    Takes::List,
    "The only ones of its tools that a model gets, by their names there",
)
.limit(Limit::Any)
.example("search");

pub const HIDDEN_TOOLS: Own = own(
    "hidden_tools",
    "tools.exclude",
    Takes::List,
    "Those of its tools that no model gets, by their names there",
)
.limit(Limit::NotEmpty)
.example("delete");

pub fn all() -> Vec<OptionField> {
    let of = |of: &'static str, all: &'static [Own]| all.iter().map(move |own| own.describe(of));

    of("setup", &SETTINGS).chain(of("skill", &SKILL)).chain(of("mcp", &SERVER)).collect()
}

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&HERMES, name, key, takes, note)
}
