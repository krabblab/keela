//! What a program may do outside of itself, as its `allow { ... }` says.

use keela_syntax::tree::{Block, Expression, ExpressionKind, Field, Label, Name, Piece};
use keela_syntax::{Code, Span};

use super::Checker;
use super::bodies::unwrapped;
use crate::project::all;
use crate::types::{Type, Words};

/// What a program asks for. It gets nothing that is not here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Permissions {
    /// Files and folders, as they stand in the source.
    pub read: Vec<String>,
    pub write: Vec<String>,
    /// Commands, by their names or paths.
    pub run: Vec<String>,
    /// Hosts, with a port when it is not the usual one, and `http://` before those without
    /// encryption.
    pub connect: Vec<String>,
    /// Hosts that do not have to prove who they are.
    pub connect_unverified: Vec<String>,
    /// Targets whose agents it can ask, by their names.
    pub ask: Vec<String>,
}

const NAMES: [&str; 6] = ["read", "write", "run", "connect", "connect_unverified", "ask"];

/// What stands in the list of a permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Path,
    Command,
    Host,
    UnverifiedHost,
    Target,
}

impl Item {
    fn of(permission: &str) -> Self {
        match permission {
            "run" => Self::Command,
            "connect" => Self::Host,
            "connect_unverified" => Self::UnverifiedHost,
            "ask" => Self::Target,
            _ => Self::Path,
        }
    }

    /// What many of them are called, and what one looks like. Keela knows no target by itself.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Path => ("paths", "notes"),
            Self::Command => ("commands", "git"),
            Self::Host => ("hosts", "api.example.com"),
            Self::UnverifiedHost => ("hosts", "nas.local"),
            Self::Target => ("targets", "TARGET"),
        }
    }
}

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
                "connect" => &mut permissions.connect,
                "connect_unverified" => &mut permissions.connect_unverified,
                "ask" => &mut permissions.ask,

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
        let kind = Item::of(&name.text);
        let (many, example) = kind.words();

        let ExpressionKind::List(items) = &unwrapped(value).kind else {
            self.report(
                Code::Permission,
                value.span,
                format!("`{}` takes a list of {many}", name.text),
                format!("Write it as in `{} = [\"{example}\"]`", name.text),
            );

            return Vec::new();
        };

        items.iter().filter_map(|item| self.asked_item(item, kind)).collect()
    }

    /// A path, a command, which has a path or a name, or a host.
    fn asked_item(&mut self, item: &Expression, kind: Item) -> Option<String> {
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
                match kind {
                    Item::Path => {
                        "Write the path itself, as in `\"notes\"`, or `\".\"` for this whole folder"
                    }

                    Item::Command => "Write the command itself, as in `\"git\"`",
                    Item::Host => "Write the host itself, as in `\"api.example.com\"`",
                    Item::UnverifiedHost => "Write the host itself, as in `\"nas.local\"`",
                    Item::Target => "Write the name of a target. `keela target list` shows them",
                },
            );

            return None;
        };

        if matches!(kind, Item::Host | Item::UnverifiedHost) {
            if let Some((what, help)) = wrong_host(text, kind) {
                self.report(Code::Permission, item.span, what, help);

                return None;
            }

            return Some(text.clone());
        }

        if kind == Item::Target {
            return self.asked_target(text, item.span);
        }

        let has_path = text.contains(['/', '\\']);

        if kind == Item::Command && !has_path && text.contains(char::is_whitespace) {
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

    /// The name of a target that is installed, and whose agent can be asked.
    fn asked_target(&mut self, name: &str, span: Span) -> Option<String> {
        if self.word(Words::Target, name, span) == Type::Invalid {
            return None;
        }

        let target = self.project.targets().iter().find(|target| target.name == name)?;

        if target.asks.is_none() {
            self.report(
                Code::Permission,
                span,
                format!("the plugin for {} cannot ask its agent", target.title),
                "Choose another target, or install a version of the plugin that can",
            );

            return None;
        }

        Some(name.to_owned())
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

/// What is wrong with a host, and what to write. Each one has a single way to be written, so that a
/// list says the same to everybody.
fn wrong_host(text: &str, kind: Item) -> Option<(&'static str, String)> {
    let is_plain = text.starts_with("http://");

    if is_plain && kind == Item::UnverifiedHost {
        return Some((
            "without encryption there is nothing to check here",
            format!("Move `\"{text}\"` to `connect`"),
        ));
    }

    if let Some(rest) = text.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or_default();

        return Some((
            "a host stands here without `https://`, which is what is used anyway",
            format!("Write `\"{host}\"`"),
        ));
    }

    let host = text.strip_prefix("http://").unwrap_or(text);

    if host.contains('*') {
        return Some((
            "each host is written out here, without `*`",
            "List the ones that the program needs".to_owned(),
        ));
    }

    if let Some((before, _)) = host.split_once('/') {
        let scheme = if is_plain { "http://" } else { "" };

        return Some((
            "a permission is for a whole host, and not for a part of it",
            format!("Write `\"{scheme}{before}\"`"),
        ));
    }

    let (name, port) = match host.rfind(':') {
        Some(at) if !host.ends_with(']') => (&host[..at], Some(&host[at + 1..])),
        _ => (host, None),
    };

    if port == Some(if is_plain { "80" } else { "443" }) {
        let scheme = if is_plain { "http://" } else { "" };

        return Some((
            "this port is the usual one, so it is left out",
            format!("Write `\"{scheme}{name}\"`"),
        ));
    }

    let inside = name.strip_prefix('[').and_then(|name| name.strip_suffix(']'));

    let is_name = match inside {
        Some(address) => address.parse::<std::net::Ipv6Addr>().is_ok(),

        None => {
            let is_part = |part: &str| !part.is_empty() && part.bytes().all(is_letter_of_a_host);

            name.split('.').all(is_part)
        }
    };

    // Without this, `080` and `80` would look like two.
    let is_port = port.is_none_or(|port| {
        !port.starts_with('0')
            && port.bytes().all(|digit| digit.is_ascii_digit())
            && port.parse::<u16>().is_ok()
    });

    (!is_name || !is_port).then(|| {
        (
            "this is no host",
            "Write its name in small letters, with a port when it needs one, as in `\"api.example.com\"` or `\"localhost:8080\"`".to_owned(),
        )
    })
}

fn is_letter_of_a_host(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
}
