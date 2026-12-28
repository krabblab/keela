//! What only Pi has, as options that go into one place each.
//!
//! The names are those of Pi, in small letters, unless a shorter one says more. What an option needs beside its value is
//! written by the module for its block.

use keela_target::OptionField;
pub use keela_target::options::Own;
use keela_target::options::{Limit, Takes};

use crate::describe::PI;

/// The tools that it begins with: <https://docs.earendil.com/pi/latest/settings#tools>.
pub const TOOLS: Own = own(
    "tools",
    "defaultTools",
    Takes::List,
    "The tools that it begins with, such as `read`, or a change to them, such as `-bash`. A project can only take some away",
).limit(Limit::Any)
.example("-bash");

const NOT_READ: &str = "Pi does not take it from a project";

/// Settings with one value: <https://docs.earendil.com/pi/latest/settings>.
pub const SETTINGS: [Own; 16] = [
    TOOLS,
    own(
        "thinking_level",
        "defaultThinkingLevel",
        Takes::Choice(&["off", "minimal", "low", "medium", "high", "xhigh", "max"]),
        "How much a model thinks before it answers. Without it, medium",
    ),
    own(
        "enabled_models",
        "enabledModels",
        Takes::List,
        "The models that people can switch between, as in `anthropic/*`",
    )
    .example("anthropic/*"),
    own("theme", "theme", Takes::Text, "The name of its colors").example("dark"),
    own(
        "hide_thinking",
        "hideThinkingBlock",
        Takes::Bool,
        "Whether it leaves out what a model thinks from what people see",
    ),
    own(
        "compaction",
        "compaction.enabled",
        Takes::Bool,
        "Whether it sums up a long conversation before there is no room left",
    ),
    own(
        "codemode",
        "codemode.mode",
        Takes::Choice(&["on", "only"]),
        "Whether the model has its tools beside the programs that it writes, or only in them",
    ),
    own(
        "max_retries",
        "retry.maxRetries",
        Takes::Int,
        "How often it tries again when a provider does not answer. Without it, 3",
    ),
    own(
        "skill_commands",
        "enableSkillCommands",
        Takes::Bool,
        "Whether the list of commands has one for each skill",
    ),
    own(
        "cache_warming",
        "cacheWarming",
        Takes::Choice(&["off", "streaming", "idle"]),
        "When it pays a little to keep a long conversation cheap. Without it, also between two questions. Only with --home",
    )
    .only_home(NOT_READ),
    own(
        "block_images",
        "images.blockImages",
        Takes::Switch,
        "Whether no picture goes to a model. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "it takes away what somebody chose for themselves"),
    own(
        "extra_usage_warning",
        "warnings.anthropicExtraUsage",
        Takes::Switch,
        "Whether it says when a subscription with Anthropic could cost more. A project cannot turn it off",
    )
    .risky(&["off"], "nobody there would know that it can cost them more"),
    own(
        "analytics",
        "enableAnalytics",
        Takes::Switch,
        "Whether the makers of Pi hear how it is used. A project cannot turn it on",
    )
    .risky(&["on"], "it takes away what somebody chose for themselves"),
    own(
        "project_trust",
        "defaultProjectTrust",
        Takes::Choice(&["ask", "never", "always"]),
        "What happens with the setup of a project that nobody decided about. Only with --home",
    ).limit(Limit::Words(&["ask", "never"]))
    .only_home(NOT_READ),
    own(
        "share_destination",
        "sessionShareDestination",
        Takes::Choice(&["auto", "gist", "radius"]),
        "Where a conversation goes when somebody shares it. Only with --home",
    )
    .only_home("it would say where the conversations of others go"),
    own(
        "session_folder",
        "sessionDir",
        Takes::Text,
        "The folder for conversations. Only with --home",
    )
    .only_home("it would say where the conversations of others are kept, also before anybody trusts the project"),
];

/// See <https://docs.earendil.com/pi/latest/skills#write-portable-frontmatter>.
pub const SKILL: [Own; 1] = [own(
    "disable_model_invocation",
    "disable-model-invocation",
    Takes::Bool,
    "Whether only people can use it, with its command",
)
.limit(Limit::Words(&["true"]))];

/// The parts of a server with one value: <https://docs.earendil.com/pi/latest/mcp#configure-servers>.
pub const SERVER: [Own; 4] = [
    own("enabled", "enabled", Takes::Bool, "Whether Pi uses it. Without it, yes").limit(Limit::Words(&["false"])),
    own("description", "description", Takes::Text, "What it offers, in one sentence for the model"),
    own("timeout", "timeout", Takes::Int, "How many seconds it has to answer. Without it, 60"),
    own(
        "exposure",
        "exposure",
        Takes::Choice(&["codemode", "deferred", "direct", "hidden"]),
        "How the model gets its tools: from programs that it writes, when it looks for them, at once, or not at all",
    ).limit(Limit::Words(&["hidden"])),
];

/// Tools of a server that are not like its others: <https://docs.earendil.com/pi/latest/mcp#control-tool-exposure>.
pub const DIRECT_TOOLS: Own = own(
    "direct_tools",
    "",
    Takes::List,
    "The tools of it that the model gets at once, whatever `exposure` says, as in `search` or `get_*`",
)
.example("search");

pub const HIDDEN_TOOLS: Own = own(
    "hidden_tools",
    "",
    Takes::List,
    "The tools of it that nobody can use, as in `delete` or `delete_*`",
)
.limit(Limit::NotEmpty)
.example("delete");

pub fn all() -> Vec<OptionField> {
    let of = |of: &'static str, options: &[Own]| {
        options.iter().map(|own| own.describe(of)).collect::<Vec<_>>()
    };

    [
        of("setup", &SETTINGS),
        of("skill", &SKILL),
        of("mcp", &SERVER),
        of("mcp", &[DIRECT_TOOLS, HIDDEN_TOOLS]),
    ]
    .concat()
}

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&PI, name, key, takes, note)
}
