//! What only Gemini CLI has, as options that go into one place each.
//!
//! The names are those of Gemini CLI, in small letters and without the group that they are in. What an option needs beside
//! its value is written by the module for its block.

use keela_target::OptionField;
pub use keela_target::options::Own;
use keela_target::options::{Limit, Takes};

use crate::describe::GEMINI_CLI;

/// The files with instructions: <https://geminicli.com/docs/cli/gemini-md#customize-the-context-file-name>.
pub const CONTEXT_FILES: Own = own(
    "context_files",
    "context.fileName",
    Takes::List,
    "The files with instructions that it reads in each folder and in ~/.gemini, all with .md at the end. Without it, only GEMINI.md",
)
.example("GEMINI.md");

/// Rules for tools by their names: <https://geminicli.com/docs/reference/policy-engine>.
pub const TOOL_RULES: [Own; 2] = [
    own("allow_tools", "", Takes::List, "Tools that it uses without a question. Only with --home")
        .example("read_file")
        .only_home(NO_RULES),
    own("deny_tools", "", Takes::List, "Tools that it never uses. Only with --home")
        .limit(Limit::NotEmpty)
        .example("read_file")
        .only_home(NO_RULES),
];

const NO_RULES: &str = "Gemini CLI reads no rules of a project";

/// Settings with one value: <https://geminicli.com/docs/reference/configuration>.
pub const SETTINGS: [Own; 15] = [
    CONTEXT_FILES,
    own(
        "approval_mode",
        "general.defaultApprovalMode",
        Takes::Choice(&["plan", "default", "auto_edit"]),
        "Whether it only plans, asks before each change, or changes files at once. A project can only choose plan",
    ).limit(Limit::Words(&["plan", "default"]))
    .risky(&["default", "auto_edit"], "it would do more there than somebody chose for themselves"),
    own(
        "checkpointing",
        "general.checkpointing.enabled",
        Takes::Switch,
        "Whether it keeps a copy before it changes a file, for `/restore`. A project cannot turn it off",
    )
    .risky(&["off"], "it takes away what somebody chose for themselves"),
    own(
        "enable_notifications",
        "general.enableNotifications",
        Takes::Bool,
        "Whether the terminal tells you when it waits or is done",
    ),
    own(
        "max_session_turns",
        "model.maxSessionTurns",
        Takes::Int,
        "How many turns a conversation keeps. Without it, all",
    ),
    own(
        "include_directories",
        "context.includeDirectories",
        Takes::List,
        "More folders that it works in. Only with --home",
    )
    .only_home("it opens folders outside of the project"),
    own(
        "respect_git_ignore",
        "context.fileFiltering.respectGitIgnore",
        Takes::Switch,
        "Whether it skips what Git ignores, often files with keys. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "it would open files that are only on one computer"),
    own(
        "respect_gemini_ignore",
        "context.fileFiltering.respectGeminiIgnore",
        Takes::Switch,
        "Whether it skips what `.geminiignore` names. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "it would open what somebody keeps from it"),
    own(
        "sandbox",
        "tools.sandbox",
        Takes::Choice(&["docker", "podman", "sandbox-exec", "runsc", "lxc", "windows-native"]),
        "What it runs in, so that it reaches less of the computer. The network stays open. Only with --home",
    ).limit(Limit::Any)
    .only_home("it would take the place of a sandbox that somebody chose for themselves"),
    own(
        "tool_sandboxing",
        "security.toolSandboxing",
        Takes::Switch,
        "Whether each tool runs in a sandbox of its own. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "commands would reach more of the computer there"),
    own(
        "disable_yolo_mode",
        "security.disableYoloMode",
        Takes::Switch,
        "Whether nobody can start it without any questions. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "it takes away what somebody chose for themselves"),
    own(
        "disable_always_allow",
        "security.disableAlwaysAllow",
        Takes::Switch,
        "Whether nobody can answer a question for good. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "it takes away what somebody chose for themselves"),
    own(
        "redact_environment",
        "security.environmentVariableRedaction.enabled",
        Takes::Switch,
        "Whether commands get no variables that can hold a secret. A project cannot turn it off",
    ).limit(Limit::Words(&["on"]))
    .risky(&["off"], "commands would get the keys of a person there"),
    own(
        "shell_timeout",
        "tools.shell.inactivityTimeout",
        Takes::Int,
        "How many seconds a command can stay silent. Without it, 300",
    ),
    own(
        "usage_statistics",
        "privacy.usageStatisticsEnabled",
        Takes::Switch,
        "Whether Google hears how it is used. A project cannot turn it on",
    )
    .risky(&["on"], "it takes away what somebody chose for themselves"),
];

/// What only a subagent has: <https://geminicli.com/docs/core/subagents#configuration-schema>.
pub const AGENT: [Own; 3] = [
    own("display_name", "display_name", Takes::Text, "What people see as its name"),
    own("max_turns", "max_turns", Takes::Int, "After how many turns it stops. Without it, 30"),
    own(
        "timeout_mins",
        "timeout_mins",
        Takes::Int,
        "After how many minutes it stops. Without it, 10",
    ),
];

/// Those that no word of Keela stands for.
pub const OTHER_TOOLS: Own = own(
    "other_tools",
    "",
    Takes::List,
    "More tools that it has beside `tools`, by the names of Gemini CLI, such as `mcp_docs_*`",
)
.limit(Limit::NotEmpty)
.example("write_todos");

/// What a hook has beside its command: <https://geminicli.com/docs/hooks/reference#configuration-schema>.
pub const HOOK: [Own; 2] = [
    own("name", "name", Takes::Text, "What people see as its name, and turn it off by"),
    own("description", "description", Takes::Text, "What it is for, in the list of hooks"),
];

/// They stand beside the command, in its group.
pub const GROUP: [Own; 2] = [
    own(
        "matcher",
        "",
        Takes::Text,
        "What else it runs for: a pattern for the names of tools, or how a session starts or ends",
    ),
    own(
        "sequential",
        "sequential",
        Takes::Bool,
        "Whether the hooks of its event wait for each other",
    ),
];

/// The settings of a server: <https://geminicli.com/docs/tools/mcp-server#configuration-properties>.
pub const SERVER: [Own; 4] = [
    own(
        "timeout",
        "timeout",
        Takes::Int,
        "How many milliseconds it has to answer. Without it, 600000",
    ),
    own("trust", "trust", Takes::Bool, "Whether nobody is asked about its tools. Only with --home")
        .only_home("its tools would run there without a question to anybody"),
    own("include_tools", "includeTools", Takes::List, "The only tools of it that Gemini CLI uses")
        .limit(Limit::Any),
    own("exclude_tools", "excludeTools", Takes::List, "The tools of it that Gemini CLI never uses")
        .limit(Limit::NotEmpty),
];

pub fn all() -> Vec<OptionField> {
    let of = |of: &'static str, options: &[Own]| {
        options.iter().map(|own| own.describe(of)).collect::<Vec<_>>()
    };

    [
        of("setup", &SETTINGS),
        of("setup", &TOOL_RULES),
        of("agent", &AGENT),
        of("agent", &[OTHER_TOOLS]),
        of("hook", &HOOK),
        of("hook", &GROUP),
        of("mcp", &SERVER),
    ]
    .concat()
}

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&GEMINI_CLI, name, key, takes, note)
}
