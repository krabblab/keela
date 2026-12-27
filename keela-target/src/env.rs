//! Files with variables, such as a `.env`.

use std::ops::Range;

use crate::yaml::Wrong;

/// A variable and what it is set to.
#[derive(Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    /// The value, with its quotes.
    pub span: Range<usize>,
}

/// The variables of a file, in order, as `python-dotenv` and programs like it read them.
///
/// # Errors
///
/// Fails at a line that programs could read in different ways, and at an end of a line that not each of them knows.
pub fn read(text: &str) -> Result<Vec<Variable>, Wrong> {
    let is_strange = |(at, letter): &(usize, char)| {
        letter.is_control() && !matches!(letter, '\t' | '\n') && !text[*at..].starts_with("\r\n")
    };

    if let Some((at, _)) = text.char_indices().find(is_strange) {
        return Err(Wrong {
            at,
            what: "this character cannot be seen, and programs read it in different ways",
        });
    }

    let mut found = Vec::new();
    let mut at = if text.starts_with('\u{feff}') { 3 } else { 0 };

    while at < text.len() {
        let end = line_end(text, at);
        let variable = variable(text, at, end)?;
        let end = variable.as_ref().map_or(end, |variable| line_end(text, variable.span.end));

        found.extend(variable);
        at = end + 1;
    }

    Ok(found)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |end| at + end)
}

fn variable(text: &str, at: usize, end: usize) -> Result<Option<Variable>, Wrong> {
    // The other half of an end of a line on Windows.
    let end = end - usize::from(text[at..end].ends_with('\r'));

    let line = &text[at..end];
    let body = line.trim_start();

    let body = match body.strip_prefix("export") {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => body,
    };

    let start = end - body.len();

    let is_name_end = |letter: char| matches!(letter, '=' | '#') || letter.is_whitespace();

    let (name, rest) = match body.strip_prefix('\'').and_then(|rest| rest.split_once('\'')) {
        Some((name, rest)) => (name, rest),
        // Without an end on this line, programs take what is on the next ones for the name, too.
        None if body.starts_with('\'') => {
            return Err(Wrong { at: start, what: "this name has no end on its line" });
        }

        None => body.split_at(body.find(is_name_end).unwrap_or(body.len())),
    };

    let Some(value) = rest.trim_start().strip_prefix('=') else {
        // A name alone takes its value away again in some programs.
        return if body.is_empty() || body.starts_with('#') {
            Ok(None)
        } else {
            Err(Wrong { at: start, what: "this line sets no variable that programs can read" })
        };
    };

    if name.is_empty() {
        return Err(Wrong { at: start, what: "a name has to be in front of the `=`" });
    }

    let behind = value.trim_start();
    let is_comment = value.len() > behind.len() && behind.starts_with('#');

    // One before a comment stands right behind the `=`.
    let start = if is_comment { end - value.len() } else { end - behind.len() };

    let (value, stop) = match behind.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let (value, length) = quoted(&text[start + 1..], quote)
                .ok_or(Wrong { at: start, what: "this text has no end" })?;

            let stop = start + 1 + length;
            let rest = text[stop..line_end(text, stop)].trim_start();

            if !rest.is_empty() && !rest.starts_with('#') {
                return Err(Wrong {
                    at: stop,
                    what: "nothing can follow a text in quotes on its line",
                });
            }

            (value, stop)
        }

        _ if is_comment => (String::new(), start),

        _ => {
            let value = bare(behind);

            (value.to_owned(), start + value.len())
        }
    };

    Ok(Some(Variable { name: name.to_owned(), value, span: start..stop }))
}

/// A value without quotes, which ends before a comment.
fn bare(value: &str) -> &str {
    let is_comment = |(at, _): &(usize, &str)| value[..*at].ends_with(char::is_whitespace);
    let end = value.match_indices('#').find(is_comment).map_or(value.len(), |(at, _)| at);

    value[..end].trim_end()
}

/// A text up to its second quote, and how long it is with that.
fn quoted(text: &str, quote: char) -> Option<(String, usize)> {
    let mut value = String::new();
    let mut letters = text.char_indices();

    while let Some((index, letter)) = letters.next() {
        if letter == quote {
            return Some((value, index + 1));
        }

        if letter != '\\' {
            value.push(letter);
            continue;
        }

        let (_, next) = letters.next()?;

        let meant = match next {
            '\\' | '\'' => next,
            '"' if quote == '"' => next,
            'a' if quote == '"' => '\u{7}',
            'b' if quote == '"' => '\u{8}',
            'f' if quote == '"' => '\u{c}',
            'n' if quote == '"' => '\n',
            'r' if quote == '"' => '\r',
            't' if quote == '"' => '\t',
            'v' if quote == '"' => '\u{b}',

            _ => {
                value.extend([letter, next]);
                continue;
            }
        };

        value.push(meant);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_read_as_programs_read_them() {
        let text = "\u{feff}A=1\r\n# B=2\nexport C = \"x # \\\"y\\\" \\\\\" # Mine.\nD='it'\nE=a#b c # d\nF=\n\n # Nothing.\nG=\"one\ntwo\"\nH=#x\nJ= # x\n'K'=1\nexport\tL=1\nI='a\\'\\n'\nA=3";

        let found: Vec<_> =
            read(text).unwrap().into_iter().map(|one| (one.name, one.value)).collect();

        let wanted = [
            ("A", "1"),
            ("C", "x # \"y\" \\"),
            ("D", "it"),
            ("E", "a#b c"),
            ("F", ""),
            ("G", "one\ntwo"),
            ("H", "#x"),
            ("J", ""),
            ("K", "1"),
            ("L", "1"),
            ("I", "a'\\n"),
            ("A", "3"),
        ];

        assert_eq!(found, wanted.map(|(name, value)| (name.to_owned(), value.to_owned())));
    }

    #[test]
    fn what_programs_read_in_different_ways_is_refused() {
        for (text, at) in [
            ("A=1\rB=2\n", 3),
            ("A=1\u{85}B=2\n", 3),
            ("A=\"1\"x\n", 5),
            ("A=\"1\nB=2\n", 2),
            ("=1\n", 0),
            ("A B=1\n", 0),
            ("A=1\nA\n", 4),
            ("A=1\nexport A # Old.\n", 11),
            ("'A=1\n", 0),
            ("B=1\n'\nA=1\n", 4),
        ] {
            assert_eq!(read(text).unwrap_err().at, at, "{text:?}");
        }
    }
}
