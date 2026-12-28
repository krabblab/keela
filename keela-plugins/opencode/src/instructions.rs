//! The instructions of a setup, in a file of their own that the configuration names.
//!
//! A new `AGENTS.md` would make OpenCode stop reading the `CLAUDE.md` beside it, and other agents would read it, too.
//! See <https://opencode.ai/docs/instructions>.

use keela_target::{Block, Existing, Output, Scope, is_name};

use crate::places;
use crate::rules::fits;

/// Where the list with the files stands in a configuration.
pub const KEY: &str = "instructions";

/// The file with the instructions of a setup, and how the configuration names it.
pub fn write(scope: Scope, setup: &Block) -> Option<(Output, String)> {
    let text = setup.field(KEY)?.value.as_text()?.trim_matches('\n');

    if text.is_empty() {
        return None;
    }

    let path = format!("{}{}.md", places::instructions(scope), setup.name);
    let named = named(scope, &path);

    Some((Output::File { path, text: format!("{text}\n"), is_executable: false }, named))
}

/// OpenCode looks for a name like this from the folder of the work up to the one of the project.
fn named(scope: Scope, path: &str) -> String {
    match scope {
        Scope::Project => path.to_owned(),
        Scope::Home => format!("~/{path}"),
    }
}

/// The name of the setup that a file is for, when the configuration names it. `None` is for a file somewhere else.
pub fn setup_of<'f>(
    scope: Scope,
    file: &'f Existing,
    all: &[String],
) -> Option<Result<&'f str, &'static str>> {
    let name = file.path.strip_prefix(&places::instructions(scope))?;

    let Some(stem) = name.strip_suffix(".md").filter(|stem| is_name(stem)) else {
        return Some(Err("no setup can have the name of this file"));
    };

    if all.iter().any(|one| names(scope, one, file)) {
        Some(Ok(stem))
    } else {
        Some(Err("no configuration names it, so OpenCode does not read it"))
    }
}

/// The same path without the `./` that somebody can write before it.
fn plain(one: &str) -> &str {
    one.strip_prefix("./").unwrap_or(one)
}

/// Whether an entry of the list means this file. A `*` in one stays in its folder.
fn names(scope: Scope, one: &str, file: &Existing) -> bool {
    let (one, path) = (plain(one), named(scope, &file.path));

    one.matches('/').count() == path.matches('/').count() && fits(one, &path)
}

/// Whether an entry of the list is about files that an export looks at by itself.
pub fn is_own(scope: Scope, one: &str) -> bool {
    plain(one).starts_with(&named(scope, &places::instructions(scope)))
}

/// Whether an entry of the list has a file. OpenCode does not say a word when it has none.
pub fn has_file(scope: Scope, one: &str, files: &[Existing]) -> bool {
    files.iter().any(|file| names(scope, one, file))
}

/// The text of a file, when it has one.
pub fn read(text: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let text = text.trim_matches('\n');

    (!text.trim().is_empty()).then(|| text.to_owned())
}
