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
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Kinds of permissions, which stand in blocks of their own.
const PERMISSIONS: [&str; 3] = ["allow", "confirm", "deny"];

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
    /// The first block of each kind and name.
    named: HashMap<(&'b str, &'b str), &'b Block>,
    told: HashSet<(Place, String)>,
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

        match self.named.get(&(kind, block.name.as_str())) {
            Some(first) if !first.is_same(block) => self.report(
                block.place,
                format!("there is another {kind} with the name `{}`", block.name),
                "Give one of them another name. A changed copy gets one with `with { name = \"...\" }`",
            ),

            Some(_) => {}

            None => {
                self.named.insert((kind, block.name.as_str()), block);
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
            && items.is_empty()
        {
            self.report(
                *place,
                "this runs nothing".to_owned(),
                "Write the command first, and then what it gets, as in `run = [\"npx\", \"server\"]`",
            );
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
    }

    fn look_at_files(&mut self, block: &Block) {
        let Some(Field { value: Value::Map(files), place, .. }) = block.field("files") else {
            return;
        };

        for (path, _) in files {
            if !is_inside(path) {
                self.report(
                    *place,
                    format!("{path:?} is no file inside of the skill"),
                    "Write a path with `/` between its parts, as in `\"scripts/check.sh\"`",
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
                Value::Block(inner) if PERMISSIONS.contains(&inner.kind.as_str()) => {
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
                            self.compare(inner, target);
                        }
                    }
                }
            }
        }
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
            self.miss(block, field, target, &format!("`{named}`"));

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

    fn miss(&mut self, block: &Block, field: &Field, target: &Description, what: &str) {
        let Block { kind, name, .. } = block;

        if field.is_optional {
            let omission = Omission {
                place: field.place,
                target: target.name.clone(),
                what: format!("{what} of the {kind} `{name}`"),
            };

            if !self.found.omitted.contains(&omission) {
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

fn is_name(name: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    let small = name.to_ascii_lowercase();

    // `com1` to `com9` and `lpt1` to `lpt9` are devices too.
    let is_port = (small.starts_with("com") || small.starts_with("lpt"))
        && small.len() == 4
        && small.ends_with(|last: char| last.is_ascii_digit());

    name.len() <= LONGEST_NAME
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name.bytes().all(is_plain)
        && !DEVICES.contains(&small.as_str())
        && !is_port
}

/// Whether a path stays in the folder it begins in, on every system.
fn is_inside(path: &str) -> bool {
    let is_part = |part: &str| {
        let stem = part.split('.').next().unwrap_or_default();

        !part.is_empty()
            && !part.ends_with(['.', ' '])
            && (stem.is_empty() || !DEVICES.contains(&stem.to_ascii_lowercase().as_str()))
    };

    let is_plain = |letter: char| !letter.is_control() && !r#"\:*?"<>|"#.contains(letter);

    path.chars().all(is_plain) && path.split('/').all(is_part)
}

/// Joins words, as in `a, b or c`.
fn either(words: impl Iterator<Item = String>) -> String {
    let mut words: Vec<_> = words.collect();
    let last = words.pop().unwrap_or_default();

    if words.is_empty() { last } else { format!("{} or {last}", words.join(", ")) }
}
