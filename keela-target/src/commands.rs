//! What a plugin leaves to a person: the commands that Keela shows, and never runs.

use crate::answers::is_line;
use crate::protocol::{Command, Proposal};
use crate::secrets::{asked_value, is_suspect};

/// More than anybody would type after a change.
const MOST_COMMANDS: usize = 10;

/// How many words one command can have, and how many characters with the blanks between them. It has to be
/// read as a whole before somebody runs it.
const MOST_WORDS: usize = 20;
const LONGEST_COMMAND: usize = 200;

/// Programs that take another command. What they run would be a second one inside of the first.
const RUNNERS: [&str; 20] = [
    "bash",
    "cmd",
    "command",
    "dash",
    "doas",
    "env",
    "eval",
    "exec",
    "fish",
    "ksh",
    "nohup",
    "powershell",
    "pwsh",
    "sh",
    "source",
    "sudo",
    "time",
    "wsl",
    "xargs",
    "zsh",
];

impl Command {
    /// The command as somebody can copy it into any shell.
    ///
    /// Its words have no letter that a shell does something with inside of double quotes, and those mean the
    /// same everywhere, also on Windows.
    pub fn line(&self) -> String {
        let words = self.words.iter().map(|word| {
            // Some shells read a list, an address, or the path of a program there.
            if word.contains(['@', ',']) || word.starts_with('=') {
                format!("\"{word}\"")
            } else {
                word.clone()
            }
        });

        words.collect::<Vec<_>>().join(" ")
    }
}

impl Proposal {
    /// What is wrong with the commands that it leaves to a person. A text that could be a secret is not
    /// repeated.
    pub fn mistakes_in_commands(&self) -> Vec<String> {
        let Self { outputs, commands } = self;

        if commands.len() > MOST_COMMANDS {
            return vec![format!(
                "it leaves {} commands to a person, and {MOST_COMMANDS} is the most",
                commands.len()
            )];
        }

        if outputs.is_empty() && !commands.is_empty() {
            return vec!["it leaves commands to a person, and writes nothing".to_owned()];
        }

        let mut found = Vec::new();

        for (index, command) in commands.iter().enumerate() {
            if let Some(why) = mistake(command) {
                found.push(format!("command {} for a person {why}", index + 1));
            }

            if commands[..index].iter().any(|other| other.words == command.words) {
                found.push(format!("command {} for a person is there twice", index + 1));
            }
        }

        found
    }
}

fn mistake(command: &Command) -> Option<&'static str> {
    let Command { words, why, when } = command;

    let length = words.iter().map(|word| word.chars().count() + 1).sum::<usize>();

    if words.len() > MOST_WORDS || length > LONGEST_COMMAND {
        return Some("is longer than 20 words or 200 characters");
    }

    if !words.first().is_some_and(|program| is_program(program)) {
        return Some("does not begin with the plain name of one program");
    }

    if !words.iter().all(|word| is_word(word)) {
        return Some(
            "has a word with something else than letters, digits, and `-_./:=@,+`, so it could be two commands",
        );
    }

    if !is_line(why) || !is_line(when) {
        return Some("needs one short line for why, and one for when");
    }

    let line = words.join(" ");

    // A flag such as `--token` has its value in the next word, so it has no place here at all.
    let is_secret = words.iter().any(|word| asked_value(word).is_some())
        || [line.as_str(), why, when].into_iter().any(looks_secret);

    is_secret.then_some("has something that looks like a secret")
}

/// Whether a secret can be in a text, also as one part of a name with dots, which hide where it begins.
pub(crate) fn looks_secret(text: &str) -> bool {
    is_suspect(text) || text.split(['.', ',', '+', ' ']).any(is_suspect)
}

/// Whether this is the name of a program, and nothing that sets a variable or runs a file of a project.
fn is_program(word: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);
    let name = word.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);

    word.starts_with(|first: char| first.is_ascii_alphanumeric())
        && word.chars().all(is_plain)
        && !RUNNERS.contains(&name)
}

/// Whether a word is one in every shell. A list of what is fine holds more back than one of what is not.
fn is_word(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_./:=@,+".contains(letter))
}
