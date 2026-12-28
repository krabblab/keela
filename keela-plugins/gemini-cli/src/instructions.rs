//! The instructions in `GEMINI.md`, which people write in, too.
//!
//! See <https://geminicli.com/docs/cli/gemini-md>.

use std::ops::Range;

use keela_target::{Output, SECTION_MARK, Scope};

use crate::places;

/// The name that Gemini CLI looks for when the settings have no other.
pub const FILE: &str = "GEMINI.md";

/// The section with the instructions of all setups. One file has only one.
pub fn write(scope: Scope, texts: &[String]) -> Result<Option<Output>, String> {
    let texts: Vec<_> =
        texts.iter().map(|text| text.trim_matches('\n')).filter(|text| !text.is_empty()).collect();

    if texts.is_empty() {
        return Ok(None);
    }

    let path = places::instructions(scope);
    let text = format!("{}\n", texts.join("\n\n"));

    if text.contains(SECTION_MARK) {
        return Err(format!(
            "the instructions have `{SECTION_MARK}` in them, and Keela marks its own part of {path} with that. \
             Take it out"
        ));
    }

    check_imports(&text)?;

    Ok(Some(Output::Section { path: path.to_owned(), text }))
}

/// The text of the file without the marks of Keela, when it has one.
pub fn read(text: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");

    let is_mark = |line: &str| {
        let inner =
            line.trim_end().strip_prefix(SECTION_MARK).and_then(|line| line.strip_suffix("-->"));

        inner.is_some_and(|inner| inner.starts_with(" begin ") || inner.starts_with(" end "))
    };

    let lines: Vec<_> = text.split('\n').filter(|line| !is_mark(line)).collect();
    let text = lines.join("\n");
    let text = text.trim_matches('\n');

    (!text.trim().is_empty()).then(|| text.to_owned())
}

/// Whether the text takes in another file.
pub fn has_import(text: &str) -> bool {
    imports(text).next().is_some()
}

/// Gemini CLI takes in any file, also one with keys, and sends it to its model.
pub fn check_imports(text: &str) -> Result<(), String> {
    match imports(text).find(|path| !path.ends_with(".md")) {
        None => Ok(()),

        Some(path) => Err(format!(
            "the instructions have `@{path}` in them, and Gemini CLI would take in that file, which can be one with keys. \
             Take it out, or put it between backticks if it is only a text"
        )),
    }
}

/// The files that the text takes in, each with its path. See <https://geminicli.com/docs/reference/memport>.
fn imports(text: &str) -> impl Iterator<Item = &str> {
    let code = code(text);

    text.match_indices('@').filter_map(move |(at, _)| {
        let is_space = |letter: char| matches!(letter, ' ' | '\t' | '\n' | '\r');
        let is_first = text[..at].chars().next_back().is_none_or(is_space);

        if !is_first || code.iter().any(|region| region.contains(&at)) {
            return None;
        }

        let path = text[at + 1..].split(is_space).next()?;
        let is_path = |first: char| first.is_ascii_alphabetic() || matches!(first, '.' | '/');

        path.starts_with(is_path).then_some(path)
    })
}

/// Where the text shows code, which begins and ends with the same number of backticks.
fn code(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();

    let mut from = 0;

    while let Some(begin) = text[from..].find('`').map(|at| from + at) {
        let most = text[begin..].bytes().take_while(|byte| *byte == b'`').count();

        let end = (1..=most).rev().find_map(|count| {
            let inner = begin + count;

            text[inner..].find(&"`".repeat(count)).map(|at| inner + at + count)
        });

        // A single one that nothing closes is only a letter.
        if let Some(end) = end {
            found.push(begin..end);
        }

        from = end.unwrap_or(begin + 1);
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_is_found_as_gemini_cli_finds_it() {
        for (text, wanted) in [
            ("@docs/a.md and\n@.env", &["docs/a.md", ".env"][..]),
            ("Run `npx @example/tickets`, not @here", &["here"]),
            ("```\n@a.md\n``` @b.md", &["b.md"]),
            ("`` ` @a.md `` @b.md", &["b.md"]),
            ("one ` @a.md", &["a.md"]),
            ("ada@example.com, @ and @1", &[]),
        ] {
            assert_eq!(imports(text).collect::<Vec<_>>(), wanted, "{text}");
        }

        assert!(check_imports("@docs/a.md").is_ok());

        assert!(check_imports("@settings.json").is_err());
    }
}
