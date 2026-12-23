//! Checks what only shows once a setup is worked out, and compares it with what its targets have.

use std::collections::{HashMap, HashSet};

use crate::describe::{Description, OptionType};
use crate::setup::{Block, Field, Place, Value};

/// A mistake in a setup.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Finding {
    pub place: Place,
    pub message: String,
    pub help: String,
}

/// Something that a target leaves out, because the source says that it may.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Omission {
    pub place: Place,
    /// The name of the target.
    pub target: String,
    /// Which part of the setup it is, such as ``the `hooks` of the agent `reviewer` ``.
    pub what: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verified {
    pub mistakes: Vec<Finding>,
    pub omitted: Vec<Omission>,
}

/// The longest name of a block. It becomes the name of a file with every target.
const LONGEST_NAME: usize = 64;

/// Names that Windows keeps for devices, whatever comes after a dot.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Blocks inside of an agent or a setup that say what it may do.
pub const PERMISSIONS: [(&str, &str); 3] = [
    ("allow", "What it does without a question"),
    ("confirm", "What it does once somebody agrees"),
    ("deny", "What it never does"),
];

/// Checks everything that a file offers to others, each with everything inside of it.
pub fn verify(blocks: &[Block], targets: &[Description]) -> Verified {
    let mut verifier = Verifier { targets, ..Verifier::default() };

    for block in blocks {
        verifier.look(block);
    }

    for block in blocks {
        let named = targets_of(block);

        for target in targets.iter().filter(|target| named.contains(&target.name.as_str())) {
            verifier.compare(block, target);
        }
    }

    verifier.found
}

/// The targets that a block names. What is inside of it goes to the same ones.
pub fn targets_of(block: &Block) -> Vec<&str> {
    block.words("targets").collect()
}

#[derive(Default)]
struct Verifier<'b> {
    targets: &'b [Description],
    /// The first block of each kind and name, in small letters, because some systems see one file.
    named: HashMap<(&'b str, String), &'b Block>,
    told: HashSet<(Place, String)>,
    left_out: HashSet<Omission>,
    found: Verified,
}

impl<'b> Verifier<'b> {
    fn report(&mut self, place: Place, message: String, help: impl Into<String>) {
        if self.told.insert((place, message.clone())) {
            self.found.mistakes.push(Finding { place, message, help: help.into() });
        }
    }

    /// Looks for what is wrong with every target.
    fn look(&mut self, block: &'b Block) {
        let kind = block.kind.as_str();

        if !is_name(&block.name) {
            self.report(
                block.place,
                format!("{:?} cannot be the name of this {kind}", block.name),
                format!(
                    "Use up to {LONGEST_NAME} letters from a to z, digits, `-`, and `_`, because it \
                     becomes the name of a file"
                ),
            );
        }

        let small = block.name.to_ascii_lowercase();

        match self.named.get(&(kind, small.clone())) {
            Some(first) if !first.is_same(block) => self.report(
                block.place,
                format!("there is another {kind} with the name `{}`", first.name),
                "Give one of them another name. A changed copy gets one with `with { name = \"...\" }`",
            ),

            Some(_) => {}

            None => {
                self.named.insert((kind, small), block);
            }
        }

        match kind {
            "mcp" => self.look_at_server(block),
            "hook" => self.look_at_hook(block),
            "skill" => self.look_at_files(block),

            _ => {}
        }

        for field in &block.fields {
            match &field.value {
                Value::Block(inner) => self.look_at_options(block, inner),

                Value::List(_) => {
                    for inner in block.listed(&field.name) {
                        self.look(inner);
                    }
                }

                _ => {}
            }
        }
    }

    fn look_at_server(&mut self, block: &Block) {
        let is_local = block.field("run").is_some();

        if is_local == block.field("url").is_some() {
            let message = if is_local {
                format!("the server `{}` has both a command and an address", block.name)
            } else {
                format!("nothing says where the server `{}` is", block.name)
            };

            self.report(
                block.place,
                message,
                "Write `run = [...]` for one that starts here, or `url = \"...\"` for one elsewhere",
            );

            return;
        }

        let unused = if is_local { "headers" } else { "environment" };

        if let Some(field) = block.field(unused) {
            let (what, instead) = if is_local {
                ("a server that starts here gets no headers", "environment")
            } else {
                ("a server elsewhere gets no environment", "headers")
            };

            self.report(field.place, what.to_owned(), format!("Write `{instead} = ...`"));
        }

        if let Some(Field { value: Value::List(items), place, .. }) = block.field("run")
            && items
                .first()
                .and_then(Value::as_text)
                .is_none_or(|command| command.trim().is_empty())
        {
            self.report(
                *place,
                "this runs nothing".to_owned(),
                "Write the command first, and then what it gets, as in `run = [\"npx\", \"server\"]`",
            );
        }

        if let Some(field) = block.field("url")
            && !field.value.as_text().is_some_and(is_address)
        {
            self.report(
                field.place,
                "this is no address of a server".to_owned(),
                "Write it as in `\"https://example.com/mcp\"`",
            );
        }

        self.look_at_keys(block, "environment", is_variable, "of a variable, such as `API_TOKEN`");
        self.look_at_keys(block, "headers", is_header, "of a header, such as `Authorization`");
    }

    /// Checks the names in a map, and that no value begins a new line.
    fn look_at_keys(&mut self, block: &Block, name: &str, fits: fn(&str) -> bool, what: &str) {
        let Some(Field { value: Value::Map(entries), place, .. }) = block.field(name) else {
            return;
        };

        // The names of headers mean the same in large and small letters.
        let mut seen = HashSet::new();

        for (key, value) in entries {
            if !fits(key) {
                self.report(
                    *place,
                    format!("{key:?} is no name here"),
                    format!("Write the name {what}"),
                );
            }

            if name == "headers" && !seen.insert(key.to_ascii_lowercase()) {
                self.report(
                    *place,
                    format!("the header {key:?} is there twice"),
                    "Remove one of them. Large and small letters do not count",
                );
            }

            if name == "headers" && value.has_control() {
                self.report(
                    *place,
                    format!("the value of {key:?} has more than one line"),
                    "Write it in one line, because a header cannot have more",
                );
            }
        }
    }

    fn look_at_hook(&mut self, block: &Block) {
        let event = block.field("on").and_then(|field| field.value.as_text());

        if let Some(field) = block.field("tools")
            && !matches!(event, Some("before_tool" | "after_tool"))
        {
            self.report(
                field.place,
                "this hook does not run because of a tool, so it cannot choose one".to_owned(),
                "Remove `tools`, or write `on = before_tool` or `on = after_tool`",
            );
        }

        if let Some(field) = block.field("run")
            && field.value.as_text().is_none_or(|command| command.trim().is_empty())
        {
            self.report(
                field.place,
                "this runs nothing".to_owned(),
                "Write a command, as in `run = \"cargo fmt\"`",
            );
        }
    }

    fn look_at_files(&mut self, block: &Block) {
        let Some(Field { value: Value::Map(files), place, .. }) = block.field("files") else {
            return;
        };

        // On some systems `A` and `a` are one file.
        let mut paths: Vec<_> =
            files.iter().map(|(path, _)| (path.to_ascii_lowercase(), path)).collect();

        paths.sort();

        for (path, _) in files {
            if !is_inside(path) {
                self.report(
                    *place,
                    format!("{path:?} is no file inside of the skill"),
                    "Write a path of plain letters, digits, `-`, `_`, `.`, and spaces, with `/` \
                     between its parts, as in `\"scripts/check.sh\"`",
                );
            }

            let small = path.to_ascii_lowercase();
            let as_folder = format!("{small}/");
            let at = paths.partition_point(|(other, _)| *other < as_folder);
            let below = paths.get(at).filter(|(other, _)| other.starts_with(&as_folder));
            let first = paths.partition_point(|(other, _)| *other < small);
            let first = paths.get(first).filter(|(_, other)| *other != path);
            let clash = below.or(first);

            if let Some((_, other)) = clash {
                self.report(
                    *place,
                    format!("{path:?} and {other:?} cannot both be there"),
                    "Give one of them another name. Large and small letters do not count, and a \
                     file cannot be a folder too",
                );
            }
        }
    }

    /// Checks the values that a target allows for its own fields.
    fn look_at_options(&mut self, around: &Block, inner: &Block) {
        let targets = self.targets;
        let target = targets.iter().find(|target| target.name == inner.kind);

        for option in target.into_iter().flat_map(|target| target.options_of(&around.kind)) {
            let (Some(field), OptionType::Choice(choices)) =
                (inner.field(&option.name), &option.takes)
            else {
                continue;
            };

            let given = field.value.as_text().unwrap_or_default();

            if !choices.iter().any(|choice| choice == given) {
                self.report(
                    field.place,
                    format!("`{}` cannot be {given:?}", option.name),
                    format!("Write {}", either(choices.iter().map(|choice| format!("{choice:?}")))),
                );
            }
        }
    }

    /// Looks for what a target has nothing for.
    fn compare(&mut self, block: &'b Block, target: &'b Description) {
        for field in block.fields.iter().filter(|field| field.name != "targets") {
            match &field.value {
                Value::Block(inner) if is_permission(&inner.kind) => {
                    let of = format!("{}.{}", block.kind, inner.kind);

                    for permission in &inner.fields {
                        self.compare_field(block, &of, permission, target);
                    }
                }

                // What is only for some target.
                Value::Block(_) => {}

                _ => {
                    if self.compare_field(block, &block.kind, field, target) {
                        for inner in block.listed(&field.name) {
                            self.compare_inner(block, inner, target);
                        }
                    }
                }
            }
        }
    }

    /// What is inside goes to the same targets, unless it says that it is not for them.
    fn compare_inner(&mut self, around: &Block, inner: &'b Block, target: &'b Description) {
        if let Some(field) = inner.field("targets")
            && !targets_of(inner).contains(&target.name.as_str())
        {
            let Block { kind, name, .. } = inner;

            self.report(
                field.place,
                format!(
                    "the {kind} `{name}` is not for {}, but `{}` is",
                    target.title, around.name
                ),
                format!("Add `{}` to its `targets`, or remove them", target.name),
            );
        }

        self.compare(inner, target);
    }

    /// Whether the target has something for a field.
    fn compare_field(
        &mut self,
        block: &Block,
        of: &str,
        field: &Field,
        target: &Description,
    ) -> bool {
        let named = match of.split_once('.') {
            Some((_, permission)) => format!("{permission}.{}", field.name),
            None => field.name.clone(),
        };

        let Some(feature) = target.feature(of, &field.name) else {
            if is_limit(of, &field.name) {
                self.miss_limit(block, field, target, &named);
            } else {
                self.miss(block, field, target, &format!("`{named}`"));
            }

            return false;
        };

        let Some(known) = &feature.words else {
            return true;
        };

        let words = match &field.value {
            Value::List(items) => items.iter().filter_map(Value::as_text).collect(),
            Value::Text(word) => vec![word.as_str()],
            _ => Vec::new(),
        };

        for word in words {
            if !known.iter().any(|known| known == word) {
                self.miss(block, field, target, &format!("`{word}` in `{named}`"));
            }
        }

        true
    }

    /// Without a limit there is more access and not less, so nobody can leave one out.
    fn miss_limit(&mut self, block: &Block, field: &Field, target: &Description, named: &str) {
        self.report(
            field.place,
            format!("{} cannot hold this {} to `{named}`", target.title, block.kind),
            format!(
                "Without it more would be possible there, so it cannot be optional. Remove it, or \
                 take `{}` out of `targets`",
                target.name
            ),
        );
    }

    fn miss(&mut self, block: &Block, field: &Field, target: &Description, what: &str) {
        let Block { kind, name, .. } = block;

        if is_needed(kind, &field.name) {
            self.report(
                field.place,
                format!("{} has nothing like {what} for this {kind}", target.title),
                format!("Leave the {kind} out there, or take `{}` out of `targets`", target.name),
            );

            return;
        }

        if field.is_optional {
            let omission = Omission {
                place: field.place,
                target: target.name.clone(),
                what: format!("{what} of the {kind} `{name}`"),
            };

            if self.left_out.insert(omission.clone()) {
                self.found.omitted.push(omission);
            }

            return;
        }

        self.report(
            field.place,
            format!("{} has nothing like {what} for this {kind}", target.title),
            format!(
                "Write `{} = optional(...)` if the setup is fine without it there, or remove it",
                field.name
            ),
        );
    }
}

fn is_permission(kind: &str) -> bool {
    PERMISSIONS.iter().any(|(name, _)| *name == kind)
}

/// Whether a block means nothing without this field.
fn is_needed(kind: &str, field: &str) -> bool {
    matches!(
        (kind, field),
        ("hook", "on" | "run") | ("mcp", "run" | "url") | ("skill", "description" | "instructions")
    )
}

/// Whether a field takes something away, so that more is possible without it.
fn is_limit(of: &str, field: &str) -> bool {
    field == "tools" || of.ends_with(".deny") || of.ends_with(".confirm")
}

fn is_name(name: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');

    name.len() <= LONGEST_NAME
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name.bytes().all(is_plain)
        && !is_device(name)
}

/// Whether Windows takes the name of a file for a device.
fn is_device(file: &str) -> bool {
    let stem = file.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let port = stem.strip_prefix("com").or_else(|| stem.strip_prefix("lpt"));

    DEVICES.contains(&stem.as_str())
        || port.is_some_and(|port| port.len() == 1 && port.as_bytes()[0].is_ascii_digit())
}

/// Whether a path stays in the folder it begins in, and means the same file on every system. Letters
/// outside of ASCII have several ways to be written, and some cannot be seen.
fn is_inside(path: &str) -> bool {
    let is_plain = |letter: char| {
        (letter.is_ascii_graphic() || letter == ' ') && !r#"\:*?"<>|"#.contains(letter)
    };

    let is_part = |part: &str| {
        !part.is_empty()
            && !part.starts_with(' ')
            && !part.ends_with(['.', ' '])
            && !is_device(part)
    };

    path.chars().all(is_plain) && path.split('/').all(is_part)
}

fn is_address(url: &str) -> bool {
    let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));

    host.is_some_and(|host| host.starts_with(|first: char| first.is_alphanumeric() || first == '['))
        && !url.contains(|letter: char| letter.is_whitespace() || letter.is_control())
}

fn is_variable(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn is_header(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

/// Joins words, as in `a, b or c`.
fn either(words: impl Iterator<Item = String>) -> String {
    let mut words: Vec<_> = words.collect();
    let last = words.pop().unwrap_or_default();

    if words.is_empty() { last } else { format!("{} or {last}", words.join(", ")) }
}
