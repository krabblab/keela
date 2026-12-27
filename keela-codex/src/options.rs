//! What only Codex has, as options that go into one place each.
//!
//! The names here are those of Codex, without the table that they are in. What an option needs beside its value
//! is written by the module for its block.

pub use keela_target::options::{Limit, Own, read, write};
use keela_target::options::{Owner, Takes};

use crate::describe::{NAME, TITLE};

const CODEX: Owner = Owner { name: NAME, title: TITLE };

const SUMMARIES: &[&str] = &["auto", "concise", "detailed", "none"];
const VERBOSITIES: &[&str] = &["low", "medium", "high"];

/// The profile that a setup is for: <https://learn.chatgpt.com/docs/config-file/config-advanced#profiles>.
pub const PROFILE: Own = own(
    "profile",
    "",
    Takes::Text,
    "The profile that has the instructions, the settings, the servers, and the hooks, for `codex --profile`. \
     Only with --home",
)
.only_home("Codex only looks for profiles at home");

/// Settings with one value: <https://learn.chatgpt.com/docs/config-file/config-reference>.
pub const SETTINGS: [Own; 18] = [
    own(
        "approval_policy",
        "approval_policy",
        Takes::Choice(&["on-request", "never"]),
        "When it asks before it does something. A project cannot choose never",
    ).limit(Limit::Words(&["on-request"]))
    .risky(&["never"], "it would work there without a question to anybody"),
    own(
        "approvals_reviewer",
        "approvals_reviewer",
        Takes::Choice(&["user", "auto_review"]),
        "Who answers when it asks. A project cannot choose auto_review",
    ).limit(Limit::Words(&["user"]))
    .risky(&["auto_review"], "a model would answer there in the place of a person"),
    own(
        "sandbox_mode",
        "sandbox_mode",
        Takes::Choice(&["read-only", "workspace-write", "danger-full-access"]),
        "What commands can reach. A project cannot choose danger-full-access",
    ).limit(Limit::Words(&["read-only", "workspace-write"]))
    .risky(&["danger-full-access"], "commands would run there without a sandbox"),
    own(
        "network_access",
        "sandbox_workspace_write.network_access",
        Takes::Bool,
        "Whether commands reach the network with workspace-write. Only with --home",
    ).limit(Limit::Words(&["false"]))
    .only_home("it opens the sandbox"),
    own(
        "writable_roots",
        "sandbox_workspace_write.writable_roots",
        Takes::List,
        "More folders that commands can change with workspace-write, as whole paths. Only with --home",
    )
    .only_home("it opens the sandbox, for paths of one computer"),
    own(
        "exclude_slash_tmp",
        "sandbox_workspace_write.exclude_slash_tmp",
        Takes::Bool,
        "Whether commands cannot change /tmp with workspace-write",
    ).limit(Limit::Words(&["true"])),
    own(
        "exclude_tmpdir_env_var",
        "sandbox_workspace_write.exclude_tmpdir_env_var",
        Takes::Bool,
        "Whether commands cannot change the folder in TMPDIR with workspace-write",
    ).limit(Limit::Words(&["true"])),
    own(
        "allow_login_shell",
        "allow_login_shell",
        Takes::Bool,
        "Whether commands can run in a login shell",
    ).limit(Limit::Words(&["false"])),
    own(
        "web_search",
        "web_search",
        Takes::Choice(&["disabled", "cached", "indexed", "live"]),
        "Whether it searches the web, and where",
    ).limit(Limit::Words(&["disabled", "cached", "indexed"])),
    own(
        "model_reasoning_effort",
        "model_reasoning_effort",
        Takes::Text,
        "How long it thinks, such as low, medium, or high. The model says which it has",
    ),
    own(
        "plan_mode_reasoning_effort",
        "plan_mode_reasoning_effort",
        Takes::Text,
        "How long it thinks while it makes a plan",
    ),
    own(
        "model_reasoning_summary",
        "model_reasoning_summary",
        Takes::Choice(SUMMARIES),
        "How much it tells about what it thinks",
    ),
    own("model_verbosity", "model_verbosity", Takes::Choice(VERBOSITIES), "How long its answers are"),
    own("review_model", "review_model", Takes::Text, "The model for `/review`"),
    own("service_tier", "service_tier", Takes::Text, "How fast it is served, such as fast"),
    own(
        "project_doc_max_bytes",
        "project_doc_max_bytes",
        Takes::Int,
        "How many bytes it reads of the instructions of a project. Without it, 32768",
    ),
    own(
        "project_doc_fallback_filenames",
        "project_doc_fallback_filenames",
        Takes::List,
        "Files with instructions where a folder has no AGENTS.md",
    ),
    own(
        "file_opener",
        "file_opener",
        Takes::Choice(&["vscode", "vscode-insiders", "windsurf", "cursor", "none"]),
        "What opens the files that it names",
    ),
];

/// The settings of a subagent: <https://learn.chatgpt.com/docs/agent-configuration/subagents>.
pub const AGENT: [Own; 3] = [
    own(
        "model_reasoning_effort",
        "model_reasoning_effort",
        Takes::Text,
        "How long it thinks, such as low, medium, or high. The model says which it has",
    ),
    own(
        "model_reasoning_summary",
        "model_reasoning_summary",
        Takes::Choice(SUMMARIES),
        "How much it tells about what it thinks",
    ),
    own(
        "model_verbosity",
        "model_verbosity",
        Takes::Choice(VERBOSITIES),
        "How long its answers are",
    ),
];

/// In a file beside the skill: <https://learn.chatgpt.com/docs/build-skills#optional-metadata>.
pub const IMPLICIT: Own = own(
    "allow_implicit_invocation",
    "policy.allow_implicit_invocation",
    Takes::Bool,
    "Whether it uses the skill by itself, and not only when somebody names it",
)
.limit(Limit::Words(&["false"]));

/// The fields of a hook that runs a command: <https://learn.chatgpt.com/docs/hooks#config-shape>.
pub const HOOK: [Own; 3] = [
    own(
        "matcher",
        "",
        Takes::Text,
        "What else it runs for, by the names of tools, or a pattern for them or for how a session starts",
    ),
    own("async", "async", Takes::Bool, "Whether nothing waits for it"),
    own("status_message", "statusMessage", Takes::Text, "What people see while it runs"),
];

/// The settings of a server: <https://learn.chatgpt.com/docs/extend/mcp#other-configuration-options>.
pub const SERVER: [Own; 7] = [
    own("enabled", "enabled", Takes::Bool, "Whether Codex uses it").limit(Limit::Words(&["false"])),
    own("required", "required", Takes::Bool, "Whether Codex does not start without it"),
    own(
        "startup_timeout_sec",
        "startup_timeout_sec",
        Takes::Int,
        "How many seconds it has to start",
    ),
    own(
        "tool_timeout_sec",
        "tool_timeout_sec",
        Takes::Int,
        "How many seconds each of its tools has",
    ),
    own("enabled_tools", "enabled_tools", Takes::List, "The only tools of it that Codex uses")
        .limit(Limit::Any),
    own("disabled_tools", "disabled_tools", Takes::List, "The tools of it that Codex never uses")
        .limit(Limit::NotEmpty),
    own(
        "default_tools_approval_mode",
        "default_tools_approval_mode",
        Takes::Choice(&["prompt", "auto", "writes", "approve"]),
        "When Codex asks before it uses its tools. A project cannot choose approve",
    )
    .limit(Limit::Words(&["prompt", "writes"]))
    .risky(&["approve"], "the tools of the server would run there without a question"),
];

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&CODEX, name, key, takes, note)
}
