//! Commands as people copy them into a shell: the usual one on Unix, and PowerShell on Windows.

use std::path::Path;

use crate::paths::plain_form;
use crate::stop::printable;

/// What a shell takes as it stands.
const PLAIN: &str = "-_./:";

/// What PowerShell reads as a single quote. Two of them are one inside of a text.
const QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'];

/// One word for the shell of this system. It can come from the setup of a stranger, so nothing in it means anything there.
pub fn word(text: &str) -> String {
    if cfg!(windows) { for_powershell(text) } else { for_unix(text) }
}

/// A command with a variable of the environment before it.
pub(crate) fn line(variable: Option<(&str, &Path)>, program: &Path, words: &[String]) -> String {
    let program = plain_form(program).display().to_string();
    let place = variable.map(|(name, value)| (name, plain_form(value).display().to_string()));

    let (place, program) = if cfg!(windows) {
        // Without quotes, it would run the folder and set nothing.
        let place = place.map(|(name, value)| format!("$env:{name}={}; ", in_quotes(&value)));
        let shown = for_powershell(&program);

        // A text alone is only a text there.
        let program = if shown == program { shown } else { format!("& {shown}") };

        (place, program)
    } else {
        let place = place.map(|(name, value)| format!("{name}={} ", for_unix(&value)));

        (place, for_unix(&program))
    };

    let words: Vec<_> = std::iter::once(&program).chain(words).map(String::as_str).collect();

    format!("{}{}", place.unwrap_or_default(), words.join(" "))
}

fn is_plain(text: &str, more: &str) -> bool {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || more.contains(letter);

    !text.is_empty() && text.chars().all(is_plain)
}

fn for_unix(text: &str) -> String {
    if is_plain(text, PLAIN) {
        text.to_owned()
    } else {
        format!("'{}'", printable(text).replace('\'', "'\\''"))
    }
}

fn for_powershell(text: &str) -> String {
    if is_plain(text, r"-_./:\") {
        return text.to_owned();
    }

    in_quotes(text)
}

/// A text for PowerShell, whatever is in it.
fn in_quotes(text: &str) -> String {
    let mut quoted = String::from("'");

    for letter in printable(text).chars() {
        quoted.push(letter);

        if QUOTES.contains(&letter) {
            quoted.push(letter);
        }
    }

    quoted.push('\'');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_in_a_word_means_anything_to_a_shell() {
        for (text, unix, powershell) in [
            ("/home/ada/desk", "/home/ada/desk", "/home/ada/desk"),
            (r"C:\desk", r"'C:\desk'", r"C:\desk"),
            ("", "''", "''"),
            ("~/x; touch PWNED; true", "'~/x; touch PWNED; true'", "'~/x; touch PWNED; true'"),
            ("$(a) `b`", "'$(a) `b`'", "'$(a) `b`'"),
            ("ada's", r"'ada'\''s'", "'ada''s'"),
            ("a\u{2019}; b", "'a\u{2019}; b'", "'a\u{2019}\u{2019}; b'"),
            ("a\nb", "'a\u{fffd}b'", "'a\u{fffd}b'"),
        ] {
            assert_eq!(for_unix(text), unix);
            assert_eq!(for_powershell(text), powershell);
        }
    }

    /// The shell itself says what it understood.
    #[cfg(unix)]
    #[test]
    fn a_shell_reads_a_line_as_it_was_meant() {
        let place = Path::new("/a b; exit 3");
        let words = [word("it's $HOME"), word("*")];
        let line = line(Some(("DESK", place)), Path::new("/usr/bin/env"), &words[..0]);
        let shown = std::process::Command::new("sh").args(["-c", &line]).output().unwrap();
        let shown = String::from_utf8(shown.stdout).unwrap();

        assert!(shown.lines().any(|line| line == "DESK=/a b; exit 3"), "{shown}");

        let line = format!("printf '%s|' {}", words.join(" "));
        let shown = std::process::Command::new("sh").args(["-c", &line]).output().unwrap();

        assert_eq!(shown.stdout, b"it's $HOME|*|");
    }
}
