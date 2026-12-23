//! What a program may do outside of itself, as its `allow { ... }` says.

use keela_syntax::Code;
use keela_syntax::tree::{Block, Expression, ExpressionKind, Field, Label, Name, Piece};

use super::Checker;
use super::bodies::unwrapped;
use crate::project::all;

/// What a program asks for. It gets nothing that is not here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    /// Files and folders, as they stand in the source.
    pub read: Vec<String>,
    pub write: Vec<String>,
    /// Commands, by their names or paths.
    pub run: Vec<String>,
}

const NAMES: [&str; 3] = ["read", "write", "run"];

impl Checker<'_> {
    /// Checks the block that gives a program its permissions, and keeps what it says.
    pub(super) fn allow(&mut self, block: &Block) {
        if let Some(Label::Name(name)) = &block.label {
            self.report(Code::BlockName, name.span, "`allow` has no name", "Write `allow { ... }`");
        }

        if self.permissions.contains_key(&self.file) {
            self.report(
                Code::Permission,
                block.kind.span,
                "this file has an `allow` already",
                "Put everything into one, so that it shows at a glance",
            );

            return;
        }

        let mut permissions = Permissions::default();
        let mut seen = Vec::new();

        for field in &block.fields {
            let (name, value) = match field {
                Field::Value(name, value) => (name, value),

                Field::Block(inner) => {
                    self.report_no_permission(&inner.kind);

                    continue;
                }
            };

            let place = match name.text.as_str() {
                "read" => &mut permissions.read,
                "write" => &mut permissions.write,
                "run" => &mut permissions.run,

                _ => {
                    self.report_no_permission(name);

                    continue;
                }
            };

            if seen.contains(&name.text.as_str()) {
                self.report(
                    Code::Permission,
                    name.span,
                    format!("`{}` is there already", name.text),
                    "Put both lists into one",
                );

                continue;
            }

            seen.push(name.text.as_str());
            *place = self.written_out(name, value);
        }

        self.permissions.insert(self.file, permissions);
    }

    /// The items of a permission, which stand there word for word: whoever reads the source has to
    /// see what the program may do, without working anything out.
    fn written_out(&mut self, name: &Name, value: &Expression) -> Vec<String> {
        let is_command = name.text == "run";

        let ExpressionKind::List(items) = &unwrapped(value).kind else {
            self.report(
                Code::Permission,
                value.span,
                format!(
                    "`{}` takes a list of {}",
                    name.text,
                    if is_command { "commands" } else { "paths" }
                ),
                format!(
                    "Write it as in `{} = [\"{}\"]`",
                    name.text,
                    if is_command { "git" } else { "notes" }
                ),
            );

            return Vec::new();
        };

        items.iter().filter_map(|item| self.place(item, is_command)).collect()
    }

    /// A path, or a command, which has a path or a name.
    fn place(&mut self, item: &Expression, is_command: bool) -> Option<String> {
        let text = match &unwrapped(item).kind {
            ExpressionKind::Text(pieces) => match pieces.as_slice() {
                [Piece::Text(text, _)] => Some(text),
                _ => None,
            },

            _ => None,
        };

        let Some(text) = text.filter(|text| !text.is_empty()) else {
            self.report(
                Code::Permission,
                item.span,
                "a permission is written out, so that everybody can read it",
                if is_command {
                    "Write the command itself, as in `\"git\"`"
                } else {
                    "Write the path itself, as in `\"notes\"`, or `\".\"` for this whole folder"
                },
            );

            return None;
        };

        let has_path = text.contains(['/', '\\']);

        if is_command && !has_path && text.contains(char::is_whitespace) {
            let first = text.split_whitespace().next().unwrap_or_default();

            self.report(
                Code::Permission,
                item.span,
                "a command stands here without what is given to it",
                format!("Write `\"{first}\"`. The program gives it the rest"),
            );

            return None;
        }

        if text.starts_with('~') {
            self.report(
                Code::Permission,
                item.span,
                "`~` means nothing in a path here",
                "Write the whole path, or one that begins where the program runs",
            );

            return None;
        }

        // Looking at one of these on Windows reaches another machine or a device, which happens
        // before anybody agreed to anything.
        if text.starts_with("//") || text.starts_with("/\\") || text.starts_with('\\') {
            self.report(
                Code::Permission,
                item.span,
                "a path cannot begin with `//` or a backslash",
                "Give the folder of another machine a letter or a place here first",
            );

            return None;
        }

        // The question to the user puts each path between two of them.
        if text.contains('`') {
            self.report(
                Code::Permission,
                item.span,
                "a path here cannot have a backtick",
                "Give the file another name, or allow the folder it is in",
            );

            return None;
        }

        Some(text.clone())
    }

    fn report_no_permission(&mut self, name: &Name) {
        let help = self
            .suggest(&name.text, NAMES.into_iter())
            .unwrap_or_else(|| format!("A program can ask for {}", all(NAMES.into_iter())));

        self.report(
            Code::Permission,
            name.span,
            format!("there is no permission `{}`", name.text),
            help,
        );
    }
}
