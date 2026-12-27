//! Files with variables, such as a `.env`.

use std::ops::Range;

/// A variable and what it is set to.
#[derive(Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    /// From its line to the end of the value, without a comment behind it.
    pub span: Range<usize>,
}

/// The variables of a file, in order. Lines that set none are nothing, as for the programs that read such a file.
pub fn read(text: &str) -> Vec<Variable> {
    let mut found = Vec::new();
    let mut at = usize::from(text.starts_with('\u{feff}')) * 3;

    while at < text.len() {
        let line = &text[at..text[at..].find('\n').map_or(text.len(), |end| at + end)];

        let variable = variable(text, at, line);

        let end = variable.as_ref().map_or(at, |variable| variable.span.end);

        found.extend(variable);
        at = text[end..].find('\n').map_or(text.len(), |next| end + next + 1);
    }

    found
}

fn variable(text: &str, at: usize, line: &str) -> Option<Variable> {
    let body = line.trim_start();
    let body = body.strip_prefix("export ").map_or(body, str::trim_start);
    let (name, value) = body.split_once('=')?;
    let name = name.trim();

    if name.is_empty() || name.starts_with('#') || name.contains(char::is_whitespace) {
        return None;
    }

    let value = value.trim_start_matches([' ', '\t']);
    let start = at + line.len() - value.len();

    let (value, end) = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => match quoted(&text[start + 1..], quote) {
            Some((value, length)) => (value, start + 1 + length),
            None => bare(value, start),
        },

        _ => bare(value, start),
    };

    Some(Variable { name: name.to_owned(), value, span: at..end })
}

fn bare(value: &str, start: usize) -> (String, usize) {
    let end = [" #", "\t#"].into_iter().filter_map(|mark| value.find(mark)).min();
    let value = value[..end.unwrap_or(value.len())].trim_end();

    // Only a comment.
    let value = if value.starts_with('#') { "" } else { value };

    (value.to_owned(), start + value.len())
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

        match next {
            '\\' | '\'' => value.push(next),
            '"' if quote == '"' => value.push(next),
            'n' if quote == '"' => value.push('\n'),
            'r' if quote == '"' => value.push('\r'),
            't' if quote == '"' => value.push('\t'),
            _ => value.extend([letter, next]),
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_read_as_programs_read_them() {
        let text = "\u{feff}A=1\r\n# B=2\nexport C = \"x # \\\"y\\\" \\\\\" # Mine.\nD='it''\nE=a#b c # d\nF=\n\nnothing\nG=\"one\ntwo\"\nH=#x\nI='a\\'\\n'\nA=3";

        let found: Vec<_> = read(text).into_iter().map(|one| (one.name, one.value)).collect();

        let wanted = [
            ("A", "1"),
            ("C", "x # \"y\" \\"),
            ("D", "it"),
            ("E", "a#b c"),
            ("F", ""),
            ("G", "one\ntwo"),
            ("H", ""),
            ("I", "a'\\n"),
            ("A", "3"),
        ];

        assert_eq!(found, wanted.map(|(name, value)| (name.to_owned(), value.to_owned())));
    }
}
