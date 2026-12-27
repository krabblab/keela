//! The instructions in `GEMINI.md`, which people write in, too.
//!
//! See <https://geminicli.com/docs/cli/gemini-md>.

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

/// Whether the text takes in another file. See <https://geminicli.com/docs/reference/memport>.
pub fn has_import(text: &str) -> bool {
    let is_import = |word: &str| {
        word.strip_prefix('@').is_some_and(|path| path.contains('/') || path.ends_with(".md"))
    };

    text.split_whitespace().any(is_import)
}
