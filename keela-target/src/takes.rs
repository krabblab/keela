//! How a setup gets into a program that keeps its settings itself, once Keela wrote the file for it.
//!
//! The plugin names the commands and reads what they say. Keela alone runs them, and only those that somebody saw when
//! they installed the plugin.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::answers::is_line;
use crate::commands::{LONGEST_COMMAND, MOST_WORDS, is_word, looks_secret};
use crate::describe::{Description, OptionField, OptionType};
use crate::names::{is_hidden, is_inside};
use crate::protocol::Scope;
use crate::secrets::asked_value;
use crate::setup::Block;
use crate::values::option;
use crate::variables::mistakes_in_variables;

/// The kind of block whose options are for all of a program.
pub(crate) const SETUP: &str = "setup";

/// How many commands one step can have.
const MOST_COMMANDS: usize = 3;

/// How many settings a program can have. Real ones have a few hundred.
const MOST_SETTINGS: usize = 10_000;

/// How long a path is that Keela shows.
const LONGEST_PATH: usize = 4_000;

/// What Keela can run so that a program takes a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Takes {
    /// The program, by its plain name. It is also one of the `programs` of the description.
    pub program: String,
    /// The file that it takes, which a setup writes in the folder of its scope.
    pub file: String,
    pub steps: Vec<Step>,

    /// The names of the variables of the environment that say where its settings are. It gets a few others anyway.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<String>,

    /// How a setup names another place for the settings than the usual one of its user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<Folder>,
}

/// The folder of a program that a person has more than once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    /// The option of a setup that has it. It takes a text.
    pub option: String,
    /// The one of the `variables` in which the program gets it.
    pub variable: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub does: Does,
    /// What runs, one after the other, without the name of the program.
    pub commands: Vec<Vec<Word>>,
}

/// What a step is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    /// Finds out what is there, and changes nothing.
    Look,
    /// Finds out whether the program would take the file, and changes nothing.
    Check,
    /// Writes all settings of the program into a new file.
    Show,
    /// Keeps a copy of what the program has, so that a person can bring it back.
    Save,
    /// Has the program take the file while it has no settings. It has to fail when there are some.
    Take,
    /// The same in the place of the settings that are there.
    Replace,
    /// Lets a program that runs begin again with its new settings.
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Word {
    Text(String),
    /// The whole path of the file that the program takes.
    File,
    /// The whole path of a file that is not there yet, and that the program makes.
    New,
}

/// What came of a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ran {
    pub does: Does,
    /// One for each command. There is none after a command that failed, and none at all when Keela only wants to know
    /// the settings in the file of a setup.
    pub ended: Vec<Ended>,

    /// What is in the file with the settings, for `show`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    pub status: i32,
    pub output: String,
    pub errors: String,
}

/// What that means. When a step failed, the plugin answers with the reason of the program instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Took {
    /// After `look`.
    Stands(Stands),
    /// After `show`.
    Settings(Vec<Setting>),
    /// After every other step. The place is the one of a copy, when the program chose that itself.
    Done { at: Option<String> },
}

/// How a program is here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    pub version: String,
    /// Where it keeps its settings, for people.
    pub home: String,
    /// Whether it has settings already.
    pub is_set_up: bool,
    pub is_running: bool,

    /// Why Keela must not run anything more, for people, such as a version that is too old. The commands in `write` are
    /// left to them then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cannot: Option<String>,
}

/// One setting. Keela shows only its name, and keeps no value but a checksum of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// Such as `channels.telegram.owner`.
    pub name: String,
    pub value: serde_json::Value,
}

impl Does {
    /// What it is for, for people.
    pub fn purpose(self) -> &'static str {
        match self {
            Self::Look => "to see what is there",
            Self::Check => "to check the file",
            Self::Show => "to read its settings",
            Self::Save => "to keep a copy of them",
            Self::Take => "to give it the file",
            Self::Replace => "to put the file in the place of all its settings",
            Self::Restart => "to start it again",
        }
    }

    /// How often a step has the file of the setup and a new one in it.
    fn needs(self) -> (usize, usize) {
        match self {
            Self::Look | Self::Save | Self::Restart => (0, 0),
            Self::Check | Self::Take | Self::Replace => (1, 0),
            Self::Show => (0, 1),
        }
    }
}

impl Step {
    /// Its commands as people read them.
    pub fn lines(&self, program: &str) -> Vec<String> {
        let line = |words: &Vec<Word>| {
            let words = words.iter().map(|word| match word {
                Word::Text(text) => text.as_str(),
                Word::File => "FILE",
                Word::New => "NEW",
            });

            std::iter::once(program).chain(words).collect::<Vec<_>>().join(" ")
        };

        self.commands.iter().map(line).collect()
    }
}

impl Takes {
    pub fn step(&self, does: Does) -> Option<&Step> {
        self.steps.iter().find(|step| step.does == does)
    }
}

impl Description {
    /// The folder that a setup names for the settings of the program, when it is not the usual one.
    ///
    /// # Errors
    ///
    /// Fails when it names more than one, because a file goes to one program.
    pub fn folder_in(&self, blocks: &[Block]) -> Result<Option<String>, String> {
        let Some(Folder { option: name, .. }) =
            self.takes.as_ref().and_then(|takes| takes.folder.as_ref())
        else {
            return Ok(None);
        };

        let setups = blocks.iter().filter(|block| block.kind == SETUP);
        let mut folders = setups.filter_map(|block| option(block, &self.name, name)?.as_text());
        let first = folders.next();

        match folders.find(|other| Some(*other) != first) {
            None => Ok(first.map(str::to_owned)),

            Some(_) => Err(format!(
                "this setup has more than one `{name}` for {}. Write a file of its own for each",
                self.title
            )),
        }
    }

    /// What is wrong with how a program takes the file.
    pub(crate) fn mistakes_in_takes(&self) -> Vec<String> {
        let Some(takes) = &self.takes else {
            return Vec::new();
        };

        let mut found = Vec::new();

        // Everything about the name was looked at there.
        if !self.programs.contains(&takes.program) {
            found.push("the program that takes a file is none of its `programs`".to_owned());
        }

        let is_place =
            [Scope::Project, Scope::Home].into_iter().any(|scope| self.owns(scope, &takes.file));

        if !is_place
            || !is_inside(&takes.file)
            || takes.file.contains('*')
            || looks_secret(&takes.file)
        {
            found
                .push("the file that a program takes is no single file of its `places`".to_owned());
        }

        let mut seen = HashSet::new();

        for step in &takes.steps {
            let name = name_of(step.does);

            if !seen.insert(step.does) {
                found.push(format!("the step `{name}` is there twice"));
            }

            if let Some(why) = mistake_in(step, &takes.program) {
                found.push(format!("the step `{name}` {why}"));
            }
        }

        for does in [Does::Look, Does::Check, Does::Show, Does::Take] {
            if !seen.contains(&does) {
                found.push(format!("the step `{}` is missing", name_of(does)));
            }
        }

        if seen.contains(&Does::Replace) && !seen.contains(&Does::Save) {
            found.push("the step `replace` needs the step `save`".to_owned());
        }

        found.extend(mistakes_in_variables(&takes.variables));

        if let Some(Folder { option, variable }) = &takes.folder {
            let is_option =
                |one: &OptionField| one.name == *option && one.takes == OptionType::Text;

            if !self.options_of(SETUP).any(is_option) || !takes.variables.contains(variable) {
                found.push(
                    "the folder of the program needs an option of a setup that takes a text, and one of its variables"
                        .to_owned(),
                );
            }
        }

        found
    }
}

/// The name of a step in the protocol.
fn name_of(does: Does) -> &'static str {
    match does {
        Does::Look => "look",
        Does::Check => "check",
        Does::Show => "show",
        Does::Save => "save",
        Does::Take => "take",
        Does::Replace => "replace",
        Does::Restart => "restart",
    }
}

/// What is wrong with a step. A text that could be a secret is not repeated.
fn mistake_in(step: &Step, program: &str) -> Option<&'static str> {
    if step.commands.is_empty() || step.commands.len() > MOST_COMMANDS {
        return Some("needs 1 to 3 commands");
    }

    let lines = step.lines(program);

    let is_long = |line: &String| line.chars().count() > LONGEST_COMMAND;

    if step.commands.iter().any(|words| words.is_empty() || words.len() >= MOST_WORDS)
        || lines.iter().any(is_long)
    {
        return Some("has a command without a word, or with more than 20 words or 200 characters");
    }

    let texts: Vec<_> = step
        .commands
        .iter()
        .flatten()
        .filter_map(|word| match word {
            Word::Text(text) => Some(text.as_str()),
            Word::File | Word::New => None,
        })
        .collect();

    if !texts.iter().all(|text| is_word(text)) {
        return Some("has a word with something else than letters, digits, and `-_./:=@,+`");
    }

    if texts.iter().any(|text| asked_value(text).is_some())
        || lines.iter().any(|line| looks_secret(line))
    {
        return Some("has something that looks like a secret");
    }

    let count =
        |wanted: &Word| step.commands.iter().flatten().filter(|word| *word == wanted).count();

    let (files, new) = step.does.needs();

    // A copy can also go to a place that the program chooses itself.
    let has_new = count(&Word::New) == new || step.does == Does::Save && count(&Word::New) == 1;

    if count(&Word::File) != files || !has_new {
        return Some(
            "needs `file` once to check or take it, `new` once to show or save something, and none of them elsewhere",
        );
    }

    None
}

impl Took {
    /// What is wrong with it for a step that ended like this.
    pub fn mistakes(&self, ran: &Ran) -> Vec<String> {
        let does = ran.does;

        // Looking can end with an error where nothing is there yet.
        if does != Does::Look && ran.ended.iter().any(|ended| ended.status != 0) {
            return vec![format!(
                "it says that `{}` is done, although a command failed",
                name_of(does)
            )];
        }

        match (self, does) {
            (Self::Stands(stands), Does::Look) => stands.mistakes(),
            (Self::Settings(settings), Does::Show) => mistakes_in_settings(settings),

            (Self::Done { at: None }, Does::Check | Does::Take | Does::Replace | Does::Restart) => {
                Vec::new()
            }

            (Self::Done { at }, Does::Save) if at.as_deref().is_none_or(is_path) => Vec::new(),
            _ => vec![format!("its answer does not fit the step `{}`", name_of(does))],
        }
    }
}

impl Stands {
    fn mistakes(&self) -> Vec<String> {
        let Self { version, home, cannot, .. } = self;

        if !is_line(version) || !is_path(home) || !cannot.as_deref().is_none_or(is_line) {
            return vec![
                "the version, the home, and what it cannot do need one short line each".to_owned(),
            ];
        }

        if [Some(version), Some(home), cannot.as_ref()]
            .into_iter()
            .flatten()
            .any(|text| looks_secret(text))
        {
            return vec![
                "how the program is here has something that looks like a secret".to_owned(),
            ];
        }

        Vec::new()
    }
}

fn mistakes_in_settings(settings: &[Setting]) -> Vec<String> {
    let count = settings.len();

    if count > MOST_SETTINGS {
        return vec![format!("it has {count} settings, and {MOST_SETTINGS} is the most")];
    }

    let mut seen = HashSet::new();

    // The name can be anything, also a secret, so it is not repeated.
    if !settings
        .iter()
        .all(|Setting { name, .. }| is_line(name) && !looks_secret(name) && seen.insert(name))
    {
        return vec![
            "each setting needs a name of one short line, once, without something that looks like a secret".to_owned(),
        ];
    }

    Vec::new()
}

/// Whether it is a path that can be shown. What it leads to is only for people.
fn is_path(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(is_hidden) && text.len() <= LONGEST_PATH
}
