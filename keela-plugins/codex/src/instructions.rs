//! The instructions in `AGENTS.md`, which other agents and people share.
//!
//! See <https://learn.chatgpt.com/docs/agent-configuration/agents-md>.

use keela_target::{Existing, Output, SECTION_MARK, Scope};

use crate::places;

/// How much Codex reads of the instructions of a project without a setting that says more.
const MOST_BYTES: i64 = 32 * 1024;

/// The section with the instructions of all setups. One file has only one. `limit` is what a setup says about how
/// much Codex reads.
pub fn write(scope: Scope, texts: &[String], limit: Option<i64>) -> Result<Option<Output>, String> {
    let texts: Vec<_> =
        texts.iter().map(|text| text.trim_matches('\n')).filter(|text| !text.is_empty()).collect();

    if texts.is_empty() {
        return Ok(None);
    }

    let [path, _] = places::instructions(scope);
    let text = format!("{}\n", texts.join("\n\n"));

    if text.contains(SECTION_MARK) {
        return Err(format!(
            "the instructions have `{SECTION_MARK}` in them, and Keela marks its own part of {path} with that. \
             Take it out"
        ));
    }

    // It would leave out the end, and tell nobody but the person who started it.
    let most = limit.unwrap_or(MOST_BYTES);

    if scope == Scope::Project && i64::try_from(text.len()).is_ok_and(|bytes| bytes > most) {
        return Err(format!(
            "the instructions have {} bytes, and Codex reads the first {most} of a project. Make them \
             shorter, or raise `project_doc_max_bytes`",
            text.len()
        ));
    }

    Ok(Some(Output::Section { path: path.to_owned(), text }))
}

/// The file that Codex reads, and the one that it does not look at because of that.
pub fn chosen(scope: Scope, files: &[Existing]) -> (Option<&Existing>, Option<&Existing>) {
    let [main, instead] =
        places::instructions(scope).map(|path| files.iter().find(|file| file.path == path));

    // At home an empty one is skipped. In a project it is enough that it is there.
    let instead = instead.filter(|file| scope == Scope::Project || !file.text.trim().is_empty());

    match instead {
        Some(file) => (Some(file), main),
        None => (main, None),
    }
}

/// The text without the lines that Keela put around its part of it.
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
