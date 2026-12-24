//! How a target gives work to its agent. The plugin says how the program is started and what its output
//! means, and only Keela starts it.

use std::collections::HashSet;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::answers::is_line;
use crate::commands::{is_program, looks_secret};
use crate::describe::{Description, Feature, OptionType};
use crate::names::{Together, is_hidden, is_inside, is_variable};
use crate::reduce::only_for;
use crate::sample::{differences, samples};
use crate::secrets::names_secret;
use crate::setup::{Block, Place, Value};

/// How many arguments a program gets, and how many bytes all of them have. Windows takes few more.
const MOST_ARGUMENTS: usize = 100;
const MOST_ARGUMENT_BYTES: usize = 30_000;

/// How many files are made for one question.
const MOST_FILES: usize = 10;

/// How many bytes the input and the files have together, so that a message can hold them.
const MOST_GIVEN_BYTES: usize = 10_000_000;

/// How many bytes an answer has.
const MOST_ANSWER_BYTES: usize = 1_000_000;

/// From here on, a text is looked for in the arguments. A shorter one can be a word that is always there.
const SHORTEST_SOUGHT: usize = 20;

/// How the variables begin that Keela sets itself.
const FOR_KEELA: &str = "KEELA_";

/// How many variables a target can name, and how long a name is. Whoever installs it reads all of them.
const MOST_VARIABLES: usize = 10;
const LONGEST_VARIABLE: usize = 60;

/// How the variables begin with which somebody makes a program load or run something else: those of the system, and those
/// of the languages in which agents and their tools are written. No list has all of them, so people see the names, too.
const LOADING_GROUPS: [&str; 24] = [
    "LD_",
    "DYLD_",
    "_RLD",
    "GCONV_",
    "GLIBC_",
    "MALLOC_",
    "BASH_",
    "NODE_",
    "NPM_CONFIG_",
    "BUN_",
    "DENO_",
    "ELECTRON_",
    "PYTHON",
    "PERL",
    "RUBY",
    "GEM_",
    "BUNDLE_",
    "JAVA_",
    "JDK_JAVA_",
    "LUA_",
    "PHP",
    "DOTNET_",
    "CORECLR_",
    "GIT_",
];

/// The same for whole names.
const LOADING: [&str; 38] = [
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SHELL",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "WINDIR",
    "ENV",
    "IFS",
    "CDPATH",
    "PS4",
    "PROMPT_COMMAND",
    "SHELLOPTS",
    "BASHOPTS",
    "ZDOTDIR",
    "FPATH",
    "LOCPATH",
    "NLSPATH",
    "TERMINFO",
    "OPENSSL_CONF",
    "OPENSSL_ENGINES",
    "OPENSSL_MODULES",
    "GTK_MODULES",
    "GTK_PATH",
    "GIO_MODULE_DIR",
    "QT_PLUGIN_PATH",
    "_JAVA_OPTIONS",
    "CLASSPATH",
    "PSMODULEPATH",
    "EDITOR",
    "VISUAL",
    "PAGER",
    "BROWSER",
    "LESSOPEN",
    "LESSCLOSE",
    "SSH_ASKPASS",
    "SUDO_ASKPASS",
];

/// The fields of an agent that can count when it is asked. Where it runs and how long is for Keela alone, and
/// what stands in blocks of its own is not passed on yet.
const ASKED_FIELDS: [&str; 5] = ["description", "instructions", "model", "tools", "budget"];

/// What a target says about giving work to its agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asks {
    /// The program of the agent, by its plain name. Keela starts no other one for this target.
    pub program: String,

    /// The fields that count when it is asked, which can be others than those that its files have. A limit is only
    /// here when the agent holds it.
    pub features: Vec<Feature>,

    /// The names of those options for an agent that count then, too. The same goes for one that is a limit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,

    /// The names of the options for an agent that take something away from it, whether they count then or not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<String>,

    /// Whether the agent only reads as long as its `allow` says nothing else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_reads: bool,

    /// Whether it reads nothing outside of the folder where it is asked, as long as its `allow` says nothing else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays_inside: bool,

    /// The names of the variables of the environment that it needs for its login, or that say where that is. Every
    /// agent gets a few others anyway. Keela gives a value to the agent alone, and the plugin sees one only when the agent
    /// writes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<String>,
}

/// What an agent has to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    /// Has only what counts for this target.
    pub agent: Block,
    /// Can be from anywhere, and no part of it is for the plugin.
    pub prompt: String,

    /// The JSON Schema of the answer. Without one, the answer is a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
}

/// How the program is started. It has no name of a program, because the description has the only one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub arguments: Vec<Argument>,

    /// What the program reads from its input.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input: String,

    /// Files that Keela makes in an empty folder of its own, which only the user can open, and removes again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Given>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Argument {
    /// Reaches the program as it is.
    Text(String),
    /// The whole path of a file of this call, by its name. Only Keela knows where that is.
    File(String),
    /// The schema of the answer, for a program that takes it in no other way. It has the form that the program wants,
    /// and nothing else is in it.
    Schema(String),
}

/// A file that the program gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    pub name: String,
    pub text: String,
}

/// How the program ended, and what it wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    /// The exit code. A program that Keela had to stop is no question for a plugin.
    pub status: i32,
    pub output: String,
    pub errors: String,
    /// Whether the task had a schema.
    pub has_schema: bool,
}

/// What the agent answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    /// JSON when the task had a schema. Keela compares it with the schema itself.
    pub text: String,
}

impl Asks {
    /// The limits that the agent is said to hold, as in `` `budget` ``. Only the plugin says so, and Keela cannot
    /// find out.
    pub fn held(&self) -> Vec<String> {
        let features = self.features.iter().filter_map(|Feature { of, field, .. }| {
            let is_limit = matches!(&**field, "tools" | "budget") && of == "agent"
                || of.ends_with(".confirm")
                || of.ends_with(".deny");

            let block = of.strip_prefix("agent").unwrap_or_default().trim_start_matches('.');
            let gap = if block.is_empty() { "" } else { "." };

            is_limit.then(|| format!("`{block}{gap}{field}`"))
        });

        let options = self.options.iter().filter(|name| self.limits.contains(name));

        features.chain(options.map(|name| format!("`{name}`"))).collect()
    }

    /// The options that are limits, and that the agent does not hold when it is asked.
    pub fn loose(&self) -> Vec<String> {
        let limits = self.limits.iter().filter(|name| !self.options.contains(name));

        limits.map(|name| format!("`{name}`")).collect()
    }
}

impl Description {
    /// The same target as it is for an agent that is asked, or nothing when none can be.
    pub fn when_asked(&self) -> Option<Self> {
        let Asks { features, options, .. } = self.asks.as_ref()?;
        let mut asked = self.clone();

        asked.features.clone_from(features);
        asked.options.retain(|option| option.of == "agent" && options.contains(&option.name));

        Some(asked)
    }

    /// What an agent has to do, with only what counts for it here. There is none when it cannot be asked.
    pub fn task(
        &self,
        agent: &Block,
        prompt: String,
        schema: Option<serde_json::Value>,
    ) -> Option<Task> {
        let asked = self.when_asked()?;

        // It is still an agent when nothing holds it to anything.
        let agent = only_for(std::slice::from_ref(agent), &asked)
            .pop()
            .unwrap_or_else(|| Block { fields: Vec::new(), ..agent.clone() });

        Some(Task { agent, prompt, schema })
    }

    /// What is wrong with how it gives work to its agent.
    pub(crate) fn mistakes_in_asks(&self) -> Vec<String> {
        let Some(Asks { program, features, options, limits, variables, .. }) = &self.asks else {
            return Vec::new();
        };

        let mut found = Vec::new();

        // The name itself can be anything, so it is not repeated.
        if !is_program(program) {
            found.push(
                "the program that is asked needs a plain name without a path, and cannot be a shell or another \
                 program that runs commands"
                    .to_owned(),
            );
        }

        for Feature { of, field, .. } in features {
            let is_known = match of.split_once('.') {
                Some((kind, _)) => kind == "agent",
                None => of == "agent" && ASKED_FIELDS.contains(&&**field),
            };

            if !is_known {
                found.push(format!("{of:?} cannot have {field:?} when it is asked"));
            }
        }

        let mut seen = HashSet::new();

        for name in options {
            let option = self.options_of("agent").find(|option| option.name == *name);

            // Its values can be secrets, and those have no place in a call.
            if option.is_none_or(|option| option.takes == OptionType::TextMap) {
                found.push(format!(
                    "the option {name:?} is none that an agent can have when it is asked"
                ));
            }

            if !seen.insert(name) {
                found.push(format!("the option {name:?} is there twice for when it is asked"));
            }
        }

        let mut seen = HashSet::new();

        for name in limits {
            if !self.options_of("agent").any(|option| option.name == *name) {
                found.push(format!("the limit {name:?} is no option of an agent"));
            }

            if !seen.insert(name) {
                found.push(format!("the limit {name:?} is there twice for when it is asked"));
            }
        }

        let mut seen = HashSet::new();

        // What does not look like a name could be the secret itself, so nothing is repeated.
        let is_wrong = |name: &String| {
            let is_plain = is_variable(name)
                && name.len() <= LONGEST_VARIABLE
                && !name.contains(|letter: char| letter.is_ascii_lowercase())
                && !name.starts_with(FOR_KEELA)
                && !looks_secret(name);

            !is_plain || !seen.insert(name.clone())
        };

        for name in variables.iter().filter(|name| is_loading(name)) {
            found.push(format!(
                "its agent cannot get the variable {name}, because that one can make a program run something else"
            ));
        }

        if variables.len() > MOST_VARIABLES || variables.iter().any(is_wrong) {
            found.push(format!(
                "the variables that its agent needs are at most {MOST_VARIABLES} names in capital letters, each once, \
                 with at most {LONGEST_VARIABLE} letters and without `{FOR_KEELA}` before them"
            ));
        }

        found
    }

    /// What is wrong with how a plugin wants to start its agent. A text that could be a secret is not repeated,
    /// and neither is one of the task.
    pub fn mistakes_in_call(&self, task: &Task, call: &Call) -> Vec<String> {
        let Call { arguments, input, files } = call;

        if self.asks.is_none() {
            return vec!["its description does not say that its agent can be asked".to_owned()];
        }

        let argument_bytes =
            arguments.iter().map(|argument| argument.text().len() + 1).sum::<usize>();
        let given_bytes = files.iter().map(|file| file.text.len()).sum::<usize>() + input.len();

        for (count, most, what) in [
            (arguments.len(), MOST_ARGUMENTS, "arguments"),
            (argument_bytes, MOST_ARGUMENT_BYTES, "bytes in its arguments"),
            (files.len(), MOST_FILES, "files"),
            (given_bytes, MOST_GIVEN_BYTES, "bytes in its input and files"),
        ] {
            if count > most {
                return vec![format!("it gives its agent {count} {what}, and {most} is the most")];
            }
        }

        let mut found = mistakes_in_files(arguments, files);

        found.extend(mistakes_in_schema(task, arguments));

        if arguments.iter().any(|argument| argument.text().contains(is_hidden)) {
            found.push("an argument for its agent has a character that nobody sees".to_owned());
        }

        if shows_task(task, arguments) {
            found.push(
                "it puts the prompt or the instructions into the arguments, which every user of the computer can see. \
                 Use the input or a file"
                    .to_owned(),
            );
        }

        if has_secret(task, call) {
            found.push("it gives its agent something that looks like a secret".to_owned());
        }

        found
    }
}

/// Whether a variable changes what a program loads or starts.
fn is_loading(name: &str) -> bool {
    LOADING.contains(&name) || LOADING_GROUPS.iter().any(|group| name.starts_with(group))
}

impl Reply {
    /// What is wrong with it for a program that ended like this. An answer of an agent that failed is none, so the
    /// plugin can only say why.
    pub fn mistakes(&self, status: i32, has_schema: bool) -> Vec<String> {
        let length = self.text.len();

        if status != 0 {
            return vec![format!("it gives an answer, although its agent ended with {status}")];
        }

        if length > MOST_ANSWER_BYTES {
            return vec![format!(
                "the answer has {length} bytes, and {MOST_ANSWER_BYTES} is the most"
            )];
        }

        if has_schema && serde_json::from_str::<IgnoredAny>(&self.text).is_err() {
            return vec!["the answer to a schema is not one JSON value".to_owned()];
        }

        Vec::new()
    }
}

impl Argument {
    fn text(&self) -> &str {
        match self {
            Self::Text(text) | Self::File(text) | Self::Schema(text) => text,
        }
    }

    fn is_schema(&self) -> bool {
        matches!(self, Self::Schema(_))
    }
}

/// A schema is not searched for the prompt, so nothing else may stand in its place.
fn mistakes_in_schema(task: &Task, arguments: &[Argument]) -> Option<String> {
    let mut schemas = arguments.iter().filter(|argument| argument.is_schema());

    let schema = schemas.next()?;

    let is_object = |text: &str| {
        serde_json::from_str::<serde_json::Value>(text).is_ok_and(|schema| schema.is_object())
    };

    if task.schema.is_none() || schemas.next().is_some() || !is_object(schema.text()) {
        return Some(
            "an argument for the schema has no schema, or the task has none, or there are two of them"
                .to_owned(),
        );
    }

    None
}

fn mistakes_in_files(arguments: &[Argument], files: &[Given]) -> Vec<String> {
    let mut found = Vec::new();

    let mut names = HashSet::new();

    let together = Together::new(files.iter().map(|file| file.name.as_str()));

    let asked: HashSet<_> = arguments
        .iter()
        .filter_map(|argument| match argument {
            Argument::File(name) => Some(name.as_str()),
            Argument::Text(_) | Argument::Schema(_) => None,
        })
        .collect();

    for Given { name, .. } in files {
        // Everything that follows repeats the name.
        if !is_inside(name) || name.contains('/') || !is_line(name) || looks_secret(name) {
            found.push("a file for its agent needs a plain name without a folder".to_owned());
            continue;
        }

        if !names.insert(name.as_str()) || together.clash(name).is_some() {
            found.push(format!("the file {name:?} for its agent is there twice"));
        }

        if !asked.contains(name.as_str()) {
            found.push(format!("no argument has the file {name:?}, so its agent never finds it"));
        }
    }

    if asked.iter().any(|name| !files.iter().any(|file| file.name == *name)) {
        found.push("an argument has a file that is not there".to_owned());
    }

    found
}

/// Whether an argument has the prompt or the instructions in it. This finds a mistake, and nobody who hides it.
fn shows_task(task: &Task, arguments: &[Argument]) -> bool {
    let instructions = task.agent.field("instructions").and_then(|field| field.value.as_text());

    let texts: Vec<_> =
        arguments.iter().filter(|one| !one.is_schema()).map(Argument::text).collect();

    // One word after another is the same text for everybody who looks.
    let line = plain(&texts.join(" "));

    [Some(task.prompt.as_str()), instructions].into_iter().flatten().any(|text| {
        let text = plain(text);

        text.len() >= SHORTEST_SOUGHT && line.contains(&text)
    })
}

/// Whether there is a secret that the plugin has from somewhere else. The prompt can have one, and whoever wrote
/// the program decides about that.
fn has_secret(task: &Task, call: &Call) -> bool {
    let is_secret = |argument: &Argument| {
        let text = argument.text();
        let name = text.split('=').next().unwrap_or_default();

        // A flag such as `--token` has its value in the next argument.
        looks_secret(text) || (name.starts_with('-') && names_secret(name))
    };

    let (schemas, others): (Vec<_>, Vec<_>) =
        call.arguments.iter().partition(|argument| argument.is_schema());

    if others.into_iter().any(is_secret) {
        return true;
    }

    let schema = task.schema.as_ref().map(ToString::to_string);

    let mut own: Vec<_> =
        [Some(task.prompt.as_str()), schema.as_deref()].into_iter().flatten().collect();

    task.agent.fields.iter().for_each(|field| texts_in(&field.value, &mut own));
    own.retain(|text| looks_secret(text));

    let own: Vec<_> = own.into_iter().map(plain).filter(|text| !text.is_empty()).collect();
    let files = call.files.iter().map(|file| file.text.as_str());
    let texts = files.chain([call.input.as_str()]).chain(schemas.into_iter().map(Argument::text));

    texts.into_iter().filter(|text| looks_secret(text)).any(|text| {
        let rest = own.iter().fold(plain(text), |rest, own| rest.replace(own, " "));

        looks_secret(&rest)
    })
}

/// A text without what a program changes when it passes it on: the ends of its lines, the spaces around and
/// between its words, and what stands for a letter inside of JSON.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());

    let mut rest = text;

    while let Some((before, after)) = rest.split_once('\\') {
        plain.push_str(before);

        // One quoted twice has more of them.
        let after = after.trim_start_matches('\\');

        rest = match after.chars().next() {
            Some('n' | 'r' | 't') => {
                plain.push(' ');
                &after[1..]
            }

            Some('u') => match letters(after) {
                Some((letter, rest)) => {
                    plain.push(letter);
                    rest
                }

                None => after,
            },

            _ => after,
        };
    }

    plain.push_str(rest);
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The letter that begins with `u` and four digits in JSON, and what comes after it. Some need a second half.
fn letters(text: &str) -> Option<(char, &str)> {
    let unit = |text: &str| u16::from_str_radix(text.strip_prefix('u')?.get(..4)?, 16).ok();

    let first = unit(text)?;
    let rest = &text[5..];

    if let Some(letter) = char::from_u32(first.into()) {
        return Some((letter, rest));
    }

    let half = rest.trim_start_matches('\\');
    let letter = char::decode_utf16([first, unit(half)?]).next()?.ok()?;

    Some((letter, &half[5..]))
}

fn texts_in<'v>(value: &'v Value, found: &mut Vec<&'v str>) {
    match value {
        Value::Text(text) => found.push(text),
        Value::List(items) => items.iter().for_each(|item| texts_in(item, found)),

        Value::Block(block) => {
            block.fields.iter().for_each(|field| texts_in(&field.value, found));
        }

        _ => {}
    }
}

/// A task that uses everything that counts when an agent is asked, and the same one again and again
/// with one difference each, whose name comes with it. There is none when the agent cannot be asked.
pub fn sample_tasks(target: &Description) -> Option<(Task, Vec<(String, Task)>)> {
    let asked = target.when_asked()?;

    let task = |blocks: &[Block]| Task {
        // It is still an agent when nothing holds it to anything.
        agent: only_for(blocks, &asked).pop().unwrap_or_else(|| Block {
            kind: "agent".to_owned(),
            name: "sample-agent".to_owned(),
            fields: Vec::new(),
            place: Place::default(),
        }),

        prompt: "Look at \"this\" with {braces}, \\ and\na second line of the prompt.".to_owned(),

        schema: Some(serde_json::json!({
            "type": "object",
            "properties": { "verdict": { "enum": ["yes", "no"] }, "why": { "type": "string" } },
            "required": ["verdict", "why"],
            "additionalProperties": false
        })),
    };

    let [_, whole] = samples(&asked);
    let whole = task(&whole);

    let mut others: Vec<_> =
        differences(&asked).map(|(name, blocks)| (format!("`{name}`"), task(&blocks))).collect();

    let prompt = "Look at something else, and say what it is.".to_owned();

    others.push(("the prompt".to_owned(), Task { prompt, ..whole.clone() }));
    others.push(("the schema".to_owned(), Task { schema: None, ..whole.clone() }));

    Some((whole, others))
}
