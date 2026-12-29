//! What only OpenClaw has, as options that go into one place each.
//!
//! The names are those of OpenClaw, in small letters, unless a shorter one says more. What an option needs beside its value is
//! written by the module for its block.

use keela_target::OptionField;
pub use keela_target::options::Own;
use keela_target::options::{Limit, Takes};

use crate::describe::OPENCLAW;

/// How conversations with several people are kept apart: <https://docs.openclaw.ai/gateway/security/access-control>.
pub const DM_SCOPE: Own = own(
    "dm_scope",
    "session.dmScope",
    Takes::Choice(&["main", "per-peer", "per-channel-peer", "per-account-channel-peer"]),
    "Whether people who write to it alone share one conversation, `main`, or each have their own. With more than one person, without it, `per-channel-peer`",
).limit(Limit::Words(&["per-peer", "per-channel-peer", "per-account-channel-peer"]));

/// Which tools it has: <https://docs.openclaw.ai/gateway/config-tools/tool-policy>.
///
/// There is no option for `tools.allow`. It takes tools away from the profile and adds none, so `messaging` with `read` in it is
/// nothing at all, and OpenClaw refuses it beside `tools.alsoAllow`.
pub const TOOLS_PROFILE: Own = own(
    "tools_profile",
    "tools.profile",
    Takes::Choice(&["minimal", "coding", "messaging", "full"]),
    "The tools that it begins with. Without it, all of them",
)
.limit(Limit::Words(&["minimal", "coding", "messaging"]));

pub const MORE_TOOLS: Own = own(
    "more_tools",
    "tools.alsoAllow",
    Takes::List,
    "Tools that it has beside those of its profile, such as `read` or `group:web`",
)
.example("read");

pub const DENIED_TOOLS: Own = own(
    "denied_tools",
    "tools.deny",
    Takes::List,
    "Tools that it never has, also when something else gives them to it",
)
.limit(Limit::NotEmpty)
.example("browser");

/// Settings with one value: <https://docs.openclaw.ai/gateway/configuration-reference>.
pub const SETTINGS: [Own; 9] = [
    own(
        "gateway_mode",
        "gateway.mode",
        Takes::Choice(&["local", "remote"]),
        "Where its Gateway runs. It does not start without this, which `openclaw onboard` writes, too",
    ),
    TOOLS_PROFILE,
    MORE_TOOLS,
    DENIED_TOOLS,
    own(
        "workspace_only",
        "tools.fs.workspaceOnly",
        Takes::Bool,
        "Whether its tools for files stay in its workspace. Without it, they reach every file of yours",
    ).limit(Limit::Words(&["true"])),
    own(
        "exec_mode",
        "tools.exec.mode",
        Takes::Choice(&["deny", "allowlist", "ask", "auto", "full"]),
        "What happens with a command: nothing runs, only what is on a list, a person decides about the rest, a model does, or all of it runs. Without it, all of it",
    ).limit(Limit::Words(&["deny", "allowlist", "ask"])),
    own(
        "thinking",
        "agents.defaults.thinkingDefault",
        Takes::Choice(&[
            "off", "minimal", "low", "medium", "high", "xhigh", "adaptive", "max", "ultra",
        ]),
        "How much a model thinks before it answers",
    ),
    own(
        "timezone",
        "agents.defaults.userTimezone",
        Takes::Text,
        "Where you are, so that it knows your time, such as `Europe/Rome`",
    )
    .example("Europe/Rome"),
    DM_SCOPE,
];

/// See <https://docs.openclaw.ai/tools/skills#skillmd-format>.
pub const SKILL: [Own; 2] = [
    own(
        "disable_model_invocation",
        "disable-model-invocation",
        Takes::Bool,
        "Whether only people can use it, with its command",
    )
    .limit(Limit::Words(&["true"])),
    own("user_invocable", "user-invocable", Takes::Bool, "Whether it has a command for people"),
];

/// The parts of a server with one value: <https://docs.openclaw.ai/cli/mcp/transports>.
pub const SERVER: [Own; 5] = [
    own("enabled", "enabled", Takes::Bool, "Whether OpenClaw uses it. Without it, yes")
        .limit(Limit::Words(&["false"])),
    own(
        "tools",
        "toolFilter.include",
        Takes::List,
        "The only ones of its tools that a model gets, by their names there",
    )
    .limit(Limit::Any)
    .example("search"),
    own(
        "hidden_tools",
        "toolFilter.exclude",
        Takes::List,
        "Those of its tools that no model gets, by their names there",
    )
    .limit(Limit::NotEmpty)
    .example("delete"),
    own("timeout", "requestTimeoutMs", Takes::Int, "How many milliseconds it has to answer"),
    own(
        "connection_timeout",
        "connectionTimeoutMs",
        Takes::Int,
        "How many milliseconds it has until it is there",
    ),
];

pub fn all() -> Vec<OptionField> {
    let of = |of: &'static str, all: &'static [Own]| all.iter().map(move |own| own.describe(of));

    of("setup", &SETTINGS).chain(of("skill", &SKILL)).chain(of("mcp", &SERVER)).collect()
}

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&OPENCLAW, name, key, takes, note)
}
