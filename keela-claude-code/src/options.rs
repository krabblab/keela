//! What only Claude Code has, as options that go into one place each.
//!
//! The names here are those of Claude Code, with `_` between their words. A place that needs more than its
//! value has a constant of its own, and the module for that place writes it.

use keela_target::options::limits;
use keela_target::{Block, Field, OptionField, OptionType, Value};

use crate::describe::NAME;
use crate::tools::split;
use crate::values::{field, get, list, text, texts};

/// An option, and where its value goes.
pub struct Own {
    pub name: &'static str,
    /// The names that lead to it, with dots between them.
    pub key: &'static str,
    pub takes: Takes,
    pub note: &'static str,
    /// The values that keep Claude Code from something. Without any word, each one does.
    limits: Option<&'static [&'static str]>,
}

#[derive(Clone, Copy)]
pub enum Takes {
    Bool,
    Int,
    Text,
    Choice(&'static [&'static str]),
    /// A list, which files can also have as one text with commas.
    List,
    /// A list, which files can also have as one text with spaces.
    Words,
    /// A list that is written as one text with commas.
    Commas,
}

const MODES: &[&str] = &["default", "acceptEdits", "plan", "auto", "dontAsk", "bypassPermissions"];
const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const COLORS: &[&str] = &["red", "blue", "green", "yellow", "purple", "orange", "pink", "cyan"];
const SHELLS: &[&str] = &["bash", "powershell"];

/// The fields at the top of a file whose text can look like a list and more, as in `[file] [format]`. See
/// <https://code.claude.com/docs/en/skills#frontmatter-reference>.
pub const HINTS: [&str; 1] = ["argument-hint"];

/// Settings with one value: <https://code.claude.com/docs/en/settings-reference>.
pub const SETTINGS: [Own; 11] = [
    own(
        "permission_mode",
        "permissions.defaultMode",
        Takes::Choice(MODES),
        "What it asks about when no rule says it. A project cannot choose auto or bypassPermissions",
    ).limit_with(&["default", "plan", "dontAsk"]),
    own(
        "effort",
        "effortLevel",
        // `max` is only for one session there.
        Takes::Choice(&["low", "medium", "high", "xhigh"]),
        "How long it thinks. At home, models since Opus 5.5 do not look at this",
    ),
    own("output_style", "outputStyle", Takes::Text, "The name of the style of its answers"),
    own("language", "language", Takes::Text, "The language of its answers, such as japanese"),
    own(
        "main_agent",
        "agent",
        Takes::Text,
        "The name of the agent that a conversation begins with",
    ),
    own(
        "thinking",
        "alwaysThinkingEnabled",
        Takes::Bool,
        "Whether models think that can do without",
    ),
    own("auto_memory", "autoMemoryEnabled", Takes::Bool, "Whether it keeps notes for later"),
    own("sandbox", "sandbox.enabled", Takes::Bool, "Whether commands run in a sandbox").limit_with(&["true"]),
    own("cleanup_days", "cleanupPeriodDays", Takes::Int, "How many days it keeps conversations"),
    own(
        "commit_attribution",
        "attribution.commit",
        Takes::Text,
        "What it adds to the message of a commit. An empty text adds nothing",
    ),
    own(
        "pull_request_attribution",
        "attribution.pr",
        Takes::Text,
        "What it adds to a pull request. An empty text adds nothing",
    ),
];

/// The fields of a subagent: <https://code.claude.com/docs/en/sub-agents#frontmatter-reference>.
pub const AGENT: [Own; 11] = [
    own(
        "disallowed_tools",
        "disallowedTools",
        Takes::Commas,
        "The tools it never gets, by their names",
    )
    .limit(),
    own("permission_mode", "permissionMode", Takes::Choice(MODES), "What it asks about")
        .limit_with(&["default", "plan", "dontAsk"]),
    own("max_turns", "maxTurns", Takes::Int, "How many steps it can take"),
    own(
        "preload_skills",
        "skills",
        Takes::List,
        "The names of skills that it has read from the start, instead of when it needs them",
    ),
    own(
        "memory",
        "memory",
        Takes::Choice(&["user", "project", "local"]),
        "Where it keeps its notes",
    ),
    own("background", "background", Takes::Bool, "Whether it always works in the background"),
    own("omit_claude_md", "omitClaudeMd", Takes::Bool, "Whether it starts without any CLAUDE.md"),
    own("effort", "effort", Takes::Choice(EFFORTS), "How long it thinks"),
    own(
        "isolation",
        "isolation",
        Takes::Choice(&["worktree"]),
        "Whether it gets a copy of the files",
    )
    .limit(),
    own("color", "color", Takes::Choice(COLORS), "Its color in the list of tasks"),
    own(
        "initial_prompt",
        "initialPrompt",
        Takes::Text,
        "The first message, when a conversation begins with this agent",
    ),
];

/// The fields of a skill: <https://code.claude.com/docs/en/skills#frontmatter-reference>.
pub const SKILL: [Own; 16] = [
    own("when_to_use", "when_to_use", Takes::Text, "More about when to use it"),
    own("argument_hint", "argument-hint", Takes::Text, "What to type behind its name, for people"),
    own("arguments", "arguments", Takes::Words, "The names of what is typed behind its name"),
    own(
        "disable_model_invocation",
        "disable-model-invocation",
        Takes::Bool,
        "Whether only a person can start it",
    )
    .limit_with(&["true"]),
    own(
        "user_invocable",
        "user-invocable",
        Takes::Bool,
        "Whether a person can start it by its name",
    ),
    own(
        "allowed_tools",
        "allowed-tools",
        Takes::Words,
        "What it does without a question while the skill is in use, as rules",
    ),
    own(
        "disallowed_tools",
        "disallowed-tools",
        Takes::Words,
        "What it never does while the skill is in use, as rules",
    )
    .limit(),
    own("model", "model", Takes::Text, "The model, when a person starts it by its name"),
    own("effort", "effort", Takes::Choice(EFFORTS), "How long it thinks"),
    own("context", "context", Takes::Choice(&["fork"]), "Whether a subagent does it"),
    own("agent", "agent", Takes::Text, "The name of the subagent that does it"),
    own("background", "background", Takes::Bool, "Whether that subagent works in the background"),
    own("paths", "paths", Takes::List, "The files it is for, as patterns"),
    own(
        "shell",
        "shell",
        Takes::Choice(SHELLS),
        "What runs the commands inside of its text, which happens as soon as it is read",
    ),
    own("license", "license", Takes::Text, "Its license"),
    own("compatibility", "compatibility", Takes::Text, "What it needs to work"),
];

/// The fields of a hook that runs a command: <https://code.claude.com/docs/en/hooks#hook-handler-fields>.
pub const HOOK: [Own; 5] = [
    own("condition", "if", Takes::Text, "The rule that a tool has to match, as in `Bash(git *)`"),
    own("async", "async", Takes::Bool, "Whether nothing waits for it"),
    own("status_message", "statusMessage", Takes::Text, "What people see while it runs"),
    own("shell", "shell", Takes::Choice(SHELLS), "What runs the command"),
    own(
        "on_failure",
        "onFailure",
        Takes::Choice(&["continue", "block"]),
        "What happens to the work when it fails",
    )
    .limit_with(&["block"]),
];

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own { name, key, takes, note, limits: None }
}

impl Own {
    const fn limit(self) -> Self {
        self.limit_with(&[])
    }

    const fn limit_with(mut self, words: &'static [&'static str]) -> Self {
        self.limits = Some(words);
        self
    }

    pub fn describe(&self, of: &str) -> OptionField {
        let takes = match self.takes {
            Takes::Bool => OptionType::Bool,
            Takes::Int => OptionType::Int,
            Takes::Text => OptionType::Text,

            Takes::Choice(choices) => {
                OptionType::Choice(choices.iter().map(ToString::to_string).collect())
            }

            Takes::List | Takes::Words | Takes::Commas => OptionType::TextList,
        };

        let limits = self.limits.map(limits);

        OptionField { limits, ..describe(of, self.name, takes, self.note) }
    }

    /// The value of the option for what a file has, unless it is something else than Claude Code takes.
    fn read(&self, value: &Value) -> Option<Value> {
        match (self.takes, value) {
            (Takes::Bool, Value::Bool(_)) | (Takes::Int, Value::Int(_)) => Some(value.clone()),

            (Takes::Bool, Value::Int(number @ 0..=1)) => Some(Value::Bool(*number == 1)),

            (Takes::Bool, Value::Text(word)) => match word.to_ascii_lowercase().as_str() {
                "yes" | "on" => Some(Value::Bool(true)),
                "no" | "off" => Some(Value::Bool(false)),
                "true" => Some(Value::Bool(true)),
                "false" => Some(Value::Bool(false)),
                _ => None,
            },

            (Takes::Text, Value::Text(_)) => Some(value.clone()),

            // Another name for the same mode. See <https://code.claude.com/docs/en/permission-modes>.
            (Takes::Choice(_), Value::Text(word))
                if self.name == "permission_mode" && word == "manual" =>
            {
                Some(text("default"))
            }

            (Takes::Choice(choices), Value::Text(word)) => {
                choices.contains(&word.as_str()).then(|| value.clone())
            }

            (Takes::List | Takes::Words | Takes::Commas, Value::List(_)) => texts(value).map(list),
            (Takes::List | Takes::Commas, Value::Text(text)) => Some(list(split(text, false))),
            (Takes::Words, Value::Text(text)) => Some(list(split(text, true))),

            _ => None,
        }
    }

    fn write(&self, value: &Value) -> Value {
        match (self.takes, texts(value)) {
            (Takes::Commas, Some(items)) => text(items.join(", ")),
            _ => value.clone(),
        }
    }
}

pub fn describe(of: &str, name: &str, takes: OptionType, note: &str) -> OptionField {
    OptionField {
        of: of.to_owned(),
        name: name.to_owned(),
        takes,
        note: note.to_owned(),
        example: None,
        scope: None,
        limits: None,
    }
}

/// The fields for a file, from the part of a block that is only for this target.
pub fn write(all: &[Own], block: &Block) -> Vec<(String, Value)> {
    let own = block.field(NAME).and_then(|field| field.value.as_block());

    let entry = |own: &Own, field: &Field| (own.key.to_owned(), own.write(&field.value));

    let found = all.iter().filter_map(|one| Some(entry(one, own?.field(one.name)?)));

    found.collect()
}

/// The options that a file sets. What it has in another form goes to `odd`, by its key.
pub fn read(all: &[Own], entries: &Value, odd: &mut Vec<String>) -> Vec<Field> {
    let mut fields = Vec::new();

    for own in all {
        let found = own.key.split('.').try_fold(entries, |value, name| get(value, name));

        if let Some(value) = found {
            match own.read(value) {
                Some(value) => fields.push(field(own.name, value)),
                None => odd.push(own.key.to_owned()),
            }
        }
    }

    fields
}
