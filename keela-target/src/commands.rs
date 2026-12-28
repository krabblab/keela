//! What a plugin leaves to a person: the commands that Keela shows, and never runs.

use std::collections::HashSet;

use crate::answers::is_line;
use crate::describe::Description;
use crate::names::LONGEST_NAME;
use crate::protocol::{Command, Output, Proposal, Undo};
use crate::secrets::{asked_value, is_suspect};

/// More than anybody would type after a change.
const MOST_COMMANDS: usize = 10;

/// How many words one command can have, and how many characters with the blanks between them. It has to be
/// read as a whole before somebody runs it.
pub(crate) const MOST_WORDS: usize = 20;
pub(crate) const LONGEST_COMMAND: usize = 200;

/// The same for one that a person copies. A job for some time of the day needs a time, a zone, and a place to answer.
const LONGEST_SHOWN: usize = 300;

/// How many programs a target can name. Somebody reads all of them when they install it.
const MOST_PROGRAMS: usize = 5;

/// Shells, their own words, and programs that take another command or a script. No target can have one of them,
/// because its name says nothing about what runs then. No list has all of them, so what holds a command back
/// is that the target names its programs, and people see them.
const RUNNERS: [&str; 63] = [
    "alias",
    "ash",
    "awk",
    "bash",
    "bun",
    "busybox",
    "cd",
    "chroot",
    "cmd",
    "command",
    "cscript",
    "csh",
    "dash",
    "deno",
    "doas",
    "elvish",
    "env",
    "eval",
    "exec",
    "export",
    "find",
    "fish",
    "gawk",
    "iex",
    "ksh",
    "mksh",
    "mshta",
    "node",
    "nohup",
    "npx",
    "nsenter",
    "nu",
    "osascript",
    "parallel",
    "perl",
    "php",
    "pkexec",
    "powershell",
    "pwsh",
    "rundll32",
    "ruby",
    "runas",
    "runuser",
    "screen",
    "set",
    "setsid",
    "sh",
    "source",
    "ssh",
    "start",
    "su",
    "sudo",
    "sudo-rs",
    "tcsh",
    "time",
    "timeout",
    "tmux",
    "toybox",
    "trap",
    "wscript",
    "wsl",
    "xargs",
    "zsh",
];

/// How Windows ends the name of a program, which nobody has to write.
pub(crate) const PROGRAM_ENDS: [&str; 6] = [".exe", ".cmd", ".bat", ".com", ".ps1", ".vbs"];

impl Command {
    /// The command as somebody can copy it into any shell.
    ///
    /// Its words have no letter that a shell does something with inside of double quotes, and those mean the
    /// same everywhere, also on Windows.
    pub fn line(&self) -> String {
        let words = self.words.iter().map(|word| {
            // Some shells read a list, an address, or the path of a program there, and all of them split at a blank.
            if word.contains(['@', ',', ' ']) || word.starts_with('=') {
                format!("\"{word}\"")
            } else {
                word.clone()
            }
        });

        words.collect::<Vec<_>>().join(" ")
    }
}

impl Description {
    /// What is wrong with the programs that it names.
    pub(crate) fn mistake_in_programs(&self) -> Option<String> {
        let programs = &self.programs;

        if programs.len() > MOST_PROGRAMS {
            return Some(format!(
                "it names {} programs for its commands, and {MOST_PROGRAMS} is the most",
                programs.len()
            ));
        }

        let is_twice = (1..programs.len()).any(|at| programs[..at].contains(&programs[at]));

        // The name itself can be anything, so it is not repeated.
        (is_twice || !programs.iter().all(|program| is_program(program))).then(|| {
            "each program for its commands needs a plain name without a path, once, and cannot be a shell or \
             another program that runs commands"
                .to_owned()
        })
    }

    /// What is wrong with the commands that a proposal leaves to a person. A text that could be a secret is
    /// not repeated.
    pub fn mistakes_in_commands(&self, proposal: &Proposal) -> Vec<String> {
        let Proposal { outputs, commands } = proposal;

        if commands.len() > MOST_COMMANDS {
            return vec![format!(
                "it leaves {} commands to a person, and {MOST_COMMANDS} is the most",
                commands.len()
            )];
        }

        if outputs.is_empty() && !commands.is_empty() {
            return vec!["it leaves commands to a person, and writes nothing".to_owned()];
        }

        let is_file = |path: &str| {
            outputs.iter().any(|one| matches!(one, Output::File { .. }) && one.path() == path)
        };

        let mut found = Vec::new();
        let mut undone = HashSet::new();

        for (index, command) in commands.iter().enumerate() {
            let number = index + 1;
            let Command { words, why, when, undo } = command;

            if let Some(mistake) = self.mistake_in(words, &[why, when]) {
                found.push(format!("command {number} for a person {mistake}"));
            }

            if commands[..index].iter().any(|other| other.words == *words) {
                found.push(format!("command {number} for a person is there twice"));
            }

            let Some(Undo { of, words, why }) = undo else { continue };

            if let Some(mistake) = self.mistake_in(words, &[why]) {
                found.push(format!("what undoes command {number} {mistake}"));
            }

            if !is_file(of) || !undone.insert(of) {
                found.push(format!(
                    "what undoes command {number} is not about a file of its own that this writes as a whole"
                ));
            }
        }

        found
    }

    /// What is wrong with the words of a command, and with the lines about it.
    fn mistake_in(&self, words: &[String], lines: &[&String]) -> Option<&'static str> {
        if !words.first().is_some_and(|program| self.programs.contains(program)) {
            return Some("does not begin with a program that the description names");
        }

        mistake_in(words, lines)
    }
}

impl Undo {
    /// Whether somebody can copy it as it is. A record can have been changed, and the description that names the
    /// programs of the plugin can be gone by then.
    pub fn is_sound(&self) -> bool {
        let Self { words, why, .. } = self;

        words.first().is_some_and(|program| is_program(program))
            && mistake_in(words, &[why]).is_none()
    }
}

/// What is wrong with the words of a command, whatever program it is, and with the lines about it.
fn mistake_in(words: &[String], lines: &[&String]) -> Option<&'static str> {
    let length = words.iter().map(|word| word.chars().count() + 1).sum::<usize>();

    if words.len() > MOST_WORDS || length > LONGEST_SHOWN {
        return Some("is longer than 20 words or 300 characters");
    }

    if !words.iter().all(|word| is_word(word) || is_phrase(word)) {
        return Some(
            "has a word with something else than letters, digits, and `-_./:=@,+`, or single blanks and `*` between \
                 them, so it could be two commands",
        );
    }

    if !lines.iter().all(|line| is_line(line)) {
        return Some("needs one short line for each reason");
    }

    let line = words.join(" ");

    // A flag such as `--token` has its value in the next word, so it has no place here at all.
    let mut parts = words.iter().flat_map(|word| word.split(' '));

    let is_secret = parts.any(|word| asked_value(word).is_some())
        || looks_secret(&line)
        || lines.iter().any(|line| looks_secret(line));

    is_secret.then_some("has something that looks like a secret")
}

/// Whether a secret can be in a text, also as one part of a name with dots, which hide where it begins.
pub(crate) fn looks_secret(text: &str) -> bool {
    is_suspect(text) || text.split(['.', ',', '+', ' ']).any(is_suspect)
}

/// Whether this is the name of a program, and nothing that sets a variable, runs a file of a project, or runs
/// something else.
pub(crate) fn is_program(word: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.".contains(letter);

    let name = word.to_ascii_lowercase();
    let mut name = name.as_str();

    // As in `bash.exe.cmd`.
    while let Some(shorter) = PROGRAM_ENDS.iter().find_map(|end| name.strip_suffix(end)) {
        name = shorter;
    }

    // As in `python3.12`.
    let name =
        name.trim_end_matches(|letter: char| letter.is_ascii_digit() || "-_.".contains(letter));

    // As in `python3m` and `pythonw`.
    let is_runner = RUNNERS.contains(&name) || name.starts_with("python");

    word.starts_with(|first: char| first.is_ascii_alphanumeric())
        && word.chars().all(is_plain)
        && !is_runner
        && !looks_secret(word)
        && word.len() <= LONGEST_NAME
}

/// Whether a word is one in every shell. A list of what is fine holds more back than one of what is not.
pub(crate) fn is_word(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_./:=@,+".contains(letter))
}

/// Whether something with blanks is one word in every shell once it has quotes, such as a time for a job.
///
/// A `*` alone, or in a path, could be all files for a program that looks for it by itself. A flag has no blank.
fn is_phrase(text: &str) -> bool {
    text.contains(' ')
        && !text.starts_with('-')
        && text.split(' ').all(|word| word == "*" || is_word(word))
}
