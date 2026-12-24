//! What only Codex has, as options that go into one place each.
//!
//! The names here are those of Codex, without the table that they are in. What an option needs beside its value
//! is written by the module for its block.

use keela_target::values::{field, get, option, texts};
use keela_target::{Block, Field, OptionField, OptionType, Scope, Value};

use crate::describe::NAME;

/// An option, and where its value goes.
#[derive(Clone, Copy)]
pub struct Own {
    pub name: &'static str,
    /// The names that lead to it, with dots between them.
    pub key: &'static str,
    takes: Takes,
    note: &'static str,
    /// Why only a person can have it, and no project.
    only_home: Option<&'static str>,
    /// A choice that no project can have, and the reason.
    ///
    /// Codex itself takes these from a project that a person trusts. Somebody who applies the setup of a
    /// project would choose for everyone else there, without them.
    risky: Option<(&'static str, &'static str)>,
}

#[derive(Clone, Copy)]
enum Takes {
    Bool,
    Int,
    Text,
    Choice(&'static [&'static str]),
    List,
}

const SUMMARIES: &[&str] = &["auto", "concise", "detailed", "none"];
const VERBOSITIES: &[&str] = &["low", "medium", "high"];

/// What a file has and an option cannot have.
const NO_VALUE: &str = "a setup has no value like this one for it";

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
    )
    .risky("never", "it would work there without a question to anybody"),
    own(
        "approvals_reviewer",
        "approvals_reviewer",
        Takes::Choice(&["user", "auto_review"]),
        "Who answers when it asks. A project cannot choose auto_review",
    )
    .risky("auto_review", "a model would answer there in the place of a person"),
    own(
        "sandbox_mode",
        "sandbox_mode",
        Takes::Choice(&["read-only", "workspace-write", "danger-full-access"]),
        "What commands can reach. A project cannot choose danger-full-access",
    )
    .risky("danger-full-access", "commands would run there without a sandbox"),
    own(
        "network_access",
        "sandbox_workspace_write.network_access",
        Takes::Bool,
        "Whether commands reach the network with workspace-write. Only with --home",
    )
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
    ),
    own(
        "exclude_tmpdir_env_var",
        "sandbox_workspace_write.exclude_tmpdir_env_var",
        Takes::Bool,
        "Whether commands cannot change the folder in TMPDIR with workspace-write",
    ),
    own(
        "allow_login_shell",
        "allow_login_shell",
        Takes::Bool,
        "Whether commands can run in a login shell",
    ),
    own(
        "web_search",
        "web_search",
        Takes::Choice(&["disabled", "cached", "indexed", "live"]),
        "Whether it searches the web, and where",
    ),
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
);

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
    own("enabled", "enabled", Takes::Bool, "Whether Codex uses it"),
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
    own("enabled_tools", "enabled_tools", Takes::List, "The only tools of it that Codex uses"),
    own("disabled_tools", "disabled_tools", Takes::List, "The tools of it that Codex never uses"),
    own(
        "default_tools_approval_mode",
        "default_tools_approval_mode",
        Takes::Choice(&["prompt", "auto", "writes", "approve"]),
        "When Codex asks before it uses its tools. A project cannot choose approve",
    )
    .risky("approve", "the tools of the server would run there without a question"),
];

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own { name, key, takes, note, only_home: None, risky: None }
}

impl Own {
    const fn only_home(mut self, why: &'static str) -> Self {
        self.only_home = Some(why);
        self
    }

    const fn risky(mut self, choice: &'static str, why: &'static str) -> Self {
        self.risky = Some((choice, why));
        self
    }

    pub fn describe(&self, of: &str) -> OptionField {
        let takes = match self.takes {
            Takes::Bool => OptionType::Bool,
            Takes::Int => OptionType::Int,
            Takes::Text => OptionType::Text,
            Takes::List => OptionType::TextList,

            Takes::Choice(choices) => {
                OptionType::Choice(choices.iter().map(ToString::to_string).collect())
            }
        };

        OptionField {
            of: of.to_owned(),
            name: self.name.to_owned(),
            takes,
            note: self.note.to_owned(),
            scope: self.only_home.map(|_| Scope::Home),
        }
    }

    /// The value that a block has for it.
    ///
    /// # Errors
    ///
    /// Fails for what only a person can choose.
    pub fn of<'b>(&self, scope: Scope, block: &'b Block) -> Result<Option<&'b Value>, String> {
        let Some(value) = option(block, NAME, self.name) else {
            return Ok(None);
        };

        const FIX: &str = "Take it out, or apply the setup with `--home`";

        match (scope, self.only_home, self.risky) {
            (Scope::Project, Some(why), _) => {
                Err(format!("no project can have `{}`, because {why}. {FIX}", self.name))
            }

            (Scope::Project, _, Some((choice, why))) if value.as_text() == Some(choice) => Err(
                format!("no project can have `{} = {choice:?}`, because {why}. {FIX}", self.name),
            ),

            _ if is_below_zero(value) => Err(format!(
                "`{}` is less than 0, and with that Codex cannot read its configuration. Give it another number",
                self.name
            )),

            _ => Ok(Some(value)),
        }
    }

    /// The option for what a file has. An error says why there is none.
    fn read(&self, scope: Scope, value: &Value) -> Result<Field, String> {
        let is_right = match (self.takes, value) {
            (Takes::Bool, Value::Bool(_)) | (Takes::Text, Value::Text(_)) => true,
            (Takes::Int, Value::Int(_)) => !is_below_zero(value),
            (Takes::Choice(choices), Value::Text(word)) => choices.contains(&word.as_str()),
            (Takes::List, value) => texts(value).is_some(),
            _ => false,
        };

        if !is_right {
            return Err(NO_VALUE.to_owned());
        }

        let own = field(self.name, value.clone());

        // It stays where it is, and whoever wants it chooses it for themselves.
        match (scope, self.only_home, self.risky) {
            (Scope::Project, Some(why), _) => {
                Err(format!("no setup for a project can have it, because {why}"))
            }

            (Scope::Project, _, Some((choice, why))) if value.as_text() == Some(choice) => {
                Err(format!("no setup for a project can have {choice:?} there, because {why}"))
            }

            _ => Ok(own),
        }
    }
}

/// No number of Codex is one of these, whatever it is for.
fn is_below_zero(value: &Value) -> bool {
    matches!(value, Value::Int(..0))
}

/// The settings for a file, each with the names that lead to it.
pub fn write(
    scope: Scope,
    all: &[Own],
    block: &Block,
) -> Result<Vec<(Vec<String>, Value)>, String> {
    let mut found = Vec::new();

    for own in all.iter().filter(|own| !own.key.is_empty()) {
        if let Some(value) = own.of(scope, block)? {
            found.push((own.key.split('.').map(str::to_owned).collect(), value.clone()));
        }
    }

    Ok(found)
}

/// The options that a file sets. What none can have goes to `left`, by its key and with the reason.
pub fn read(
    scope: Scope,
    all: &[Own],
    entries: &Value,
    left: &mut Vec<(String, String)>,
) -> Vec<Field> {
    let mut fields = Vec::new();

    for own in all.iter().filter(|own| !own.key.is_empty()) {
        let found = own.key.split('.').try_fold(entries, |value, name| get(value, name));

        match found.map(|value| own.read(scope, value)) {
            Some(Ok(field)) => fields.push(field),
            Some(Err(why)) => left.push((own.key.to_owned(), why)),

            None => {}
        }
    }

    fields
}
