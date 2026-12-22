//! Declarations: what they are called, and what they say about their types.

use std::collections::HashMap;
use std::rc::Rc;

use keela_syntax::tree::{self, ItemKind, Label, Name, Slot};

use super::bodies::Frame;
use super::{Checker, Enum, Field, Known, MAX_PARAMETERS, Meaning, Record, item_name, kind_of};
use crate::graph;
use crate::project::{Import, all};
use crate::types::{Id, Kind, Signature, Type};

/// Types that are always there.
const SIMPLE: [(&str, Type); 11] = [
    ("Bool", Type::Bool),
    ("Int", Type::Int),
    ("Decimal", Type::Decimal),
    ("String", Type::Text),
    ("Any", Type::Any),
    ("Error", Type::Error),
    ("Agent", Type::Block(Kind::Agent)),
    ("Skill", Type::Block(Kind::Skill)),
    ("Hook", Type::Block(Kind::Hook)),
    ("Mcp", Type::Block(Kind::Mcp)),
    // It can also take a type.
    ("Result", Type::Invalid),
];

/// Types that take another one.
const HOLDERS: [&str; 4] = ["List", "Map", "Option", "Result"];

/// Functions that make a result or an option. A match looks for the same words, so nothing else
/// can have them.
pub(super) const MAKERS: [&str; 3] = ["some", "ok", "failed"];

impl<'p> Checker<'p> {
    /// Learns what a file declares, before anything in it is checked.
    pub(super) fn declare(&mut self) {
        let items = &self.tree().items;

        for (item, declared) in items.iter().enumerate() {
            let Some(name) = item_name(&declared.kind) else {
                continue;
            };

            let id = Id { file: self.file, item };

            if let ItemKind::Use(_) = declared.kind {
                if let Some(meaning) = self.imported(item) {
                    self.name_item(name, meaning);
                }
            } else {
                self.name_item(name, Meaning::Item(id));
            }

            // Enums need nothing else, and records and functions refer to them.
            if let ItemKind::Enum(choices) = &declared.kind {
                let known = self.enumeration(choices);

                self.known.insert(id, Known::Enum(Rc::new(known)));
            }
        }

        self.declare_records();

        for (item, declared) in items.iter().enumerate() {
            let known = match &declared.kind {
                ItemKind::Function(function) => Known::Function(Rc::new(self.signature(function))),

                ItemKind::Block(block) => Known::Value(self.block_kind(block)),
                _ => continue,
            };

            self.known.insert(Id { file: self.file, item }, known);
        }
    }

    fn name_item(&mut self, name: &'p Name, meaning: Meaning) {
        if MAKERS.contains(&name.text.as_str()) {
            return self.report_maker(name);
        }

        let is_type = SIMPLE.iter().any(|(simple, _)| *simple == name.text)
            || HOLDERS.contains(&name.text.as_str());

        if is_type {
            return self.report(
                name.span,
                format!("`{}` is a type of the language", name.text),
                "Choose another name",
            );
        }

        let earlier = self.names[self.file].get(name.text.as_str()).map(|(_, span)| *span);

        if let Some(earlier) = earlier {
            let line = self.line(earlier);

            return self.report(
                name.span,
                format!("`{}` is taken already, on line {line}", name.text),
                "Choose another name",
            );
        }

        self.names[self.file].insert(&name.text, (meaning, name.span));
    }

    pub(super) fn report_maker(&mut self, name: &Name) {
        self.report(
            name.span,
            format!("`{}` makes a value of the language, so nothing else has this name", name.text),
            "Choose another name",
        );
    }

    /// What an import brings, if the other file lets it.
    fn imported(&mut self, item: usize) -> Option<Meaning> {
        let module = &self.project.modules[self.file];
        let position = module.imports.binary_search_by_key(&item, |(item, _)| *item).ok()?;

        match &module.imports[position].1 {
            Import::File(file) => Some(Meaning::File(*file)),
            Import::Item(file, name) => self.exported(*file, name).map(Meaning::Item),
        }
    }

    /// Finds a public declaration of another file.
    pub(super) fn exported(&mut self, file: usize, name: &Name) -> Option<Id> {
        let other = &self.project.modules[file];
        let shown = other.source.name();

        let found = match self.names[file].get(name.text.as_str()) {
            // What another file imports is not its own to give.
            Some((Meaning::Item(id), _)) if id.file == file => *id,

            _ => {
                let names = self.names[file].iter();
                let own = names.filter(|(_, (meaning, _))| {
                    matches!(meaning, Meaning::Item(id) if other.file.items[id.item].public)
                });

                let help = self
                    .suggest(&name.text, own.map(|(name, _)| *name))
                    .unwrap_or_else(|| "Look for its name there".to_owned());

                self.report(name.span, format!("`{shown}` has no `{}`", name.text), help);

                return None;
            }
        };

        if !other.file.items[found.item].public {
            self.report(
                name.span,
                format!("`{}` is private to `{shown}`", name.text),
                "Write `pub` before it there",
            );

            return None;
        }

        Some(found)
    }

    fn enumeration(&mut self, choices: &tree::Enum) -> Enum {
        let mut values = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for value in &choices.values {
            if seen.insert(value.text.as_str()) {
                values.push(value.text.clone());
            } else {
                self.report(
                    value.span,
                    format!("`{}` has the value `{}` already", choices.name.text, value.text),
                    "Remove one of them",
                );
            }
        }

        if values.is_empty() {
            self.report(
                choices.name.span,
                format!("`{}` has no values, so nothing can be one", choices.name.text),
                "Add one, as in `{ low, high }`",
            );
        }

        let known = values.iter().cloned().collect();

        Enum { values, known }
    }

    /// Learns the fields of all records, which may refer to each other in any order.
    fn declare_records(&mut self) {
        let items = &self.tree().items;

        let records: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(item, declared)| match &declared.kind {
                ItemKind::Record(record) => Some((item, record)),
                _ => None,
            })
            .collect();

        let position: HashMap<_, _> =
            records.iter().enumerate().map(|(index, (item, _))| (*item, index)).collect();

        let mut fields: Vec<_> =
            records.iter().map(|(_, record)| self.fields(&record.name, &record.fields)).collect();

        // One edge for each record that is anywhere in a field, and one when it is the field
        // itself.
        let here = self.file;

        let edges = |fields: &Vec<Field>, whole: bool| -> Vec<usize> {
            let types = fields.iter().map(|field| &field.of);

            let named = types.filter_map(|of| {
                let core = if whole { of } else { innermost(of) };

                match core {
                    Type::Record(id, _) if id.file == here => position.get(&id.item).copied(),
                    _ => None,
                }
            });

            named.collect()
        };

        let whole: Vec<_> = fields.iter().map(|fields| edges(fields, true)).collect();
        let any: Vec<_> = fields.iter().map(|fields| edges(fields, false)).collect();

        for group in graph::groups(&whole) {
            if graph::is_cycle(&group, &whole) {
                let way = graph::way_around(&group, &whole);
                let name = &records[way[0]].1.name;

                let through = if way.len() == 1 {
                    String::new()
                } else {
                    let others = way[1..].iter().map(|index| records[*index].1.name.text.as_str());

                    format!(", through {}", all(others))
                };

                self.report(
                    name.span,
                    format!("a `{}` would hold another one without end{through}", name.text),
                    format!("Let one of the fields be missing, as in `Option<{}>`", name.text),
                );
            }
        }

        // Those that a record refers to come first. In a circle all of them share the answer.
        for group in graph::groups(&any) {
            let all_of = |test: fn(&Self, &Type) -> bool| {
                group.iter().flat_map(|index| &fields[*index]).all(|field| {
                    let inside_group = match innermost(&field.of) {
                        Type::Record(id, _) if id.file == here => position
                            .get(&id.item)
                            .is_some_and(|index| group.binary_search(index).is_ok()),
                        _ => false,
                    };

                    inside_group && !field.of.can_fail() || test(self, &field.of)
                })
            };

            let comparable = all_of(Self::is_comparable);
            let answerable = all_of(Self::is_answerable);

            for index in group {
                let fields = std::mem::take(&mut fields[index]);

                let by_name = fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| (field.name.clone(), index))
                    .collect();

                let id = Id { file: here, item: records[index].0 };
                let record = Record { fields, by_name, comparable, answerable };

                self.known.insert(id, Known::Record(Rc::new(record)));
            }
        }
    }

    fn fields(&mut self, record: &Name, slots: &[Slot]) -> Vec<Field> {
        let mut seen = std::collections::HashSet::new();
        let mut fields = Vec::new();

        for slot in slots {
            if !seen.insert(slot.name.text.as_str()) {
                self.report(
                    slot.name.span,
                    format!("`{}` has the field `{}` already", record.text, slot.name.text),
                    "Remove one of them",
                );

                continue;
            }

            fields.push(Field {
                name: slot.name.text.clone(),
                of: self.type_of(&slot.annotation),
                has_default: slot.default.is_some(),
            });
        }

        fields
    }

    fn signature(&mut self, function: &tree::Function) -> Signature {
        let mut needed = 0;

        for (index, slot) in function.parameters.iter().enumerate() {
            if slot.default.is_some() {
                continue;
            }

            if needed < index {
                self.report(
                    slot.name.span,
                    format!("`{}` needs a value, and one before it does not", slot.name.text),
                    "Put the parameters with a default last",
                );
            }

            needed = index + 1;
        }

        if let Some(extra) = function.parameters.get(MAX_PARAMETERS) {
            self.report(
                extra.name.span,
                format!("a function takes at most {MAX_PARAMETERS} values"),
                "Put them into a record",
            );
        }

        Signature {
            parameters: function
                .parameters
                .iter()
                .take(MAX_PARAMETERS)
                .map(|slot| self.type_of(&slot.annotation))
                .collect(),

            needed: needed.min(MAX_PARAMETERS),
            returns: function.returns.as_ref().map_or(Type::Nothing, |of| self.type_of(of)),
        }
    }

    /// What a type in the source stands for.
    pub(super) fn type_of(&mut self, written: &tree::Type) -> Type {
        let name = written.name.text.as_str();
        let count = written.arguments.len();

        if HOLDERS.contains(&name) && !(name == "Result" && count == 0) {
            return self.holder(written);
        }

        if name == "Result" {
            return Type::result(Type::Nothing);
        }

        let simple = SIMPLE.iter().find(|(simple, _)| *simple == name);
        let of = simple.map_or_else(|| self.named_type(&written.name), |(_, of)| of.clone());

        if count > 0 && of != Type::Invalid {
            self.report(
                written.span,
                format!("`{name}` takes no other type"),
                format!("Write `{name}`"),
            );

            return Type::Invalid;
        }

        of
    }

    fn holder(&mut self, written: &tree::Type) -> Type {
        let name = written.name.text.as_str();
        let arguments: Vec<_> = written.arguments.iter().map(|of| self.type_of(of)).collect();

        match (name, arguments.as_slice()) {
            ("List", [of]) => Type::list(of.clone()),
            ("Option", [of]) => Type::option(of.clone()),
            ("Result", [of]) => Type::result(of.clone()),
            ("Map", [Type::Text | Type::Invalid, of]) => Type::map(of.clone()),

            ("Map", [_, of]) => {
                self.report(
                    written.arguments[0].span,
                    "the keys of a map are strings",
                    format!("Write `Map<String, {of}>`"),
                );

                Type::Invalid
            }

            _ => {
                let (what, example) = match name {
                    "Map" => ("the type of its keys and that of its values", "Map<String, Int>"),
                    "List" => ("the type of its items", "List<String>"),
                    "Option" => ("the type of what can be missing", "Option<String>"),
                    _ => ("the type of what it gives when it works", "Result<String>"),
                };

                self.report(
                    written.span,
                    format!("`{name}` takes {what}"),
                    format!("Write it as in `{example}`"),
                );

                Type::Invalid
            }
        }
    }

    /// A record or an enum, by its name.
    pub(super) fn named_type(&mut self, name: &Name) -> Type {
        let text = name.text.as_str();

        if let Some((Meaning::Item(id), _)) = self.names[self.file].get(text).copied() {
            let shown = Rc::from(text);

            return match self.project.modules[id.file].file.items[id.item].kind {
                ItemKind::Record(_) => Type::Record(id, shown),
                ItemKind::Enum(_) => Type::Enum(id, shown),
                _ => Type::Invalid,
            };
        }

        // What other languages call the same things.
        let familiar = match text {
            "Str" | "Text" | "Char" => Some("String"),
            "Integer" | "Number" | "Long" => Some("Int"),
            "Float" | "Double" | "Real" => Some("Decimal"),
            "Boolean" => Some("Bool"),
            "Array" | "Vec" | "Set" => Some("List"),
            "Dict" | "Object" | "Hash" => Some("Map"),
            "Optional" | "Maybe" => Some("Option"),
            _ => None,
        };

        let own = self.names[self.file].keys().copied();
        let types = own.filter(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
        let always = SIMPLE.iter().map(|(name, _)| *name).chain(HOLDERS);

        let help = familiar
            .map(|name| format!("Write `{name}`"))
            .or_else(|| self.suggest(text, types.chain(always)))
            .unwrap_or_else(|| {
                format!("Declare it with `record {text} {{ ... }}`, or bring it with `use`")
            });

        self.report(name.span, format!("there is no type `{text}`"), help);

        Type::Invalid
    }

    /// What a block at the top of a file is. What stands in it is not checked yet.
    fn block_kind(&mut self, block: &tree::Block) -> Type {
        if block.kind.text == "allow" {
            if let Some(Label::Name(name)) = &block.label {
                self.report(name.span, "`allow` has no name", "Write `allow { ... }`");
            }

            return Type::Nothing;
        }

        let of = self.kind(&block.kind);

        if block.label.is_none() && of != Type::Invalid {
            let kind = &block.kind.text;

            self.report(
                block.kind.span,
                format!("this {kind} has no name"),
                format!("Write it as in `{kind} reviewer {{ ... }}`"),
            );
        }

        of
    }

    pub(super) fn kind(&mut self, word: &Name) -> Type {
        if let Some(kind) = kind_of(&word.text) {
            return Type::Block(kind);
        }

        let words = Kind::ALL.iter().map(|kind| kind.word());

        let help = self
            .suggest(&word.text, words.clone())
            .unwrap_or_else(|| format!("Keela knows {}", all(words)));

        self.report(word.span, format!("there is no kind of block `{}`", word.text), help);

        Type::Invalid
    }

    /// Checks the values in a declaration.
    pub(super) fn check_item(&mut self, item: usize) {
        let id = Id { file: self.file, item };

        match &self.tree().items[item].kind {
            ItemKind::Const(binding) => {
                self.frame = Frame::constant();

                let of = self.binding(binding);

                // One in a circle has been given up already.
                self.known.entry(id).or_insert(Known::Value(of));
            }

            ItemKind::Function(function) => {
                self.defaults(&function.parameters);
                self.function(function, id);
            }

            ItemKind::Record(record) => self.defaults(&record.fields),

            ItemKind::Block(block) => {
                if let Some(Label::Text(text)) = &block.label {
                    self.frame = Frame::constant();
                    self.check(text, &Type::Text);
                }
            }

            ItemKind::Use(_) | ItemKind::Enum(_) => {}
        }
    }

    fn defaults(&mut self, slots: &[Slot]) {
        self.frame = Frame::constant();

        for slot in slots {
            if let Some(default) = &slot.default {
                let of = self.type_of(&slot.annotation);

                self.check(default, &of);
            }
        }
    }

    pub(super) fn is_comparable(&self, of: &Type) -> bool {
        match of {
            Type::Any | Type::Error | Type::Nothing | Type::Result(_) => false,
            Type::Block(_) | Type::Function(_) => false,

            Type::List(inner) | Type::Map(inner) | Type::Option(inner) => self.is_comparable(inner),

            Type::Record(id, _) => match self.known(*id) {
                Some(Known::Record(record)) => record.comparable,
                _ => true,
            },

            _ => true,
        }
    }

    /// Whether an agent can write such a value in its answer.
    pub(super) fn is_answerable(&self, of: &Type) -> bool {
        match of {
            Type::Any => true,

            Type::List(inner) | Type::Map(inner) | Type::Option(inner) => self.is_answerable(inner),

            Type::Record(id, _) => match self.known(*id) {
                Some(Known::Record(record)) => record.answerable,
                _ => true,
            },

            other => self.is_comparable(other),
        }
    }
}

fn innermost(of: &Type) -> &Type {
    std::iter::successors(Some(of), |of| of.inside()).last().unwrap_or(of)
}
