//! Declarations: what they are called, and what they say about their types.

use std::collections::HashMap;
use std::rc::Rc;

use keela_syntax::Code;
use keela_syntax::tree::{self, ItemKind, Label, Name, Slot};

use super::bodies::Frame;
use super::mentions::defaults_of;
use super::{Checker, Enum, Field, Known, MAX_PARAMETERS, Meaning, Record, item_name, kind_of};
use crate::graph;
use crate::project::{Import, all};
use crate::types::{Id, Kind, Signature, Type};
use crate::units::Measure;

/// Types that are always there.
const SIMPLE: [(&str, Type); 15] = [
    ("Bool", Type::Bool),
    ("Int", Type::Int),
    ("Decimal", Type::Decimal),
    ("Duration", Type::Amount(Measure::Duration)),
    ("Tokens", Type::Amount(Measure::Tokens)),
    ("Usd", Type::Amount(Measure::Usd)),
    ("Eur", Type::Amount(Measure::Eur)),
    ("Gbp", Type::Amount(Measure::Gbp)),
    ("String", Type::Text),
    ("Any", Type::Any),
    ("Error", Type::Error),
    ("Agent", Type::Block(Kind::Agent)),
    ("Skill", Type::Block(Kind::Skill)),
    ("Hook", Type::Block(Kind::Hook)),
    ("Mcp", Type::Block(Kind::Mcp)),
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
                let meaning = self.imported(item).unwrap_or(Meaning::Unknown);

                self.name_item(name, meaning);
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

        if is_of_language(&name.text) {
            return self.report(
                Code::Taken,
                name.span,
                format!("`{}` is a type of the language", name.text),
                "Choose another name",
            );
        }

        let earlier = self.names[self.file].get(name.text.as_str()).map(|(_, span)| *span);

        if let Some(earlier) = earlier {
            let line = self.line(earlier);

            return self.report(
                Code::Taken,
                name.span,
                format!("`{}` is taken already, on line {line}", name.text),
                "Choose another name",
            );
        }

        self.names[self.file].insert(&name.text, (meaning, name.span));
    }

    pub(super) fn report_maker(&mut self, name: &Name) {
        self.report(
            Code::Taken,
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

                self.report(
                    Code::Import,
                    name.span,
                    format!("`{shown}` has no `{}`", name.text),
                    help,
                );

                return None;
            }
        };

        if !other.file.items[found.item].public {
            self.report(
                Code::Private,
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
                    Code::Declaration,
                    value.span,
                    format!("`{}` has the value `{}` already", choices.name.text, value.text),
                    "Remove one of them",
                );
            }
        }

        if values.is_empty() {
            self.report(
                Code::Declaration,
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

        let names: Vec<_> = records.iter().map(|(_, record)| &record.name).collect();
        let places: HashMap<_, _> =
            records.iter().enumerate().map(|(index, (item, _))| (*item, index)).collect();

        let mut fields: Vec<_> =
            records.iter().map(|(_, record)| self.fields(&record.name, &record.fields)).collect();

        self.report_endless(&names, &fields, &places);

        let edges: Vec<Vec<_>> = fields
            .iter()
            .map(|fields| {
                fields.iter().filter_map(|field| self.record_in(&field.of, &places)).collect()
            })
            .collect();

        // Those that a record refers to come first. In a circle all of them share the answer.
        for group in graph::groups(&edges) {
            let all_of = |test: fn(&Self, &Type) -> bool| {
                group.iter().flat_map(|index| &fields[*index]).all(|field| {
                    let inside = self.record_in(&field.of, &places);

                    inside.is_some_and(|index| group.binary_search(&index).is_ok())
                        || test(self, &field.of)
                })
            };

            let comparable = all_of(Self::is_comparable);
            let answerable = all_of(Self::is_answerable);

            for index in group {
                let fields = std::mem::take(&mut fields[index]);
                let names = fields.iter().map(|field| field.name.clone());
                let by_name = names.enumerate().map(|(index, name)| (name, index)).collect();
                let needed = fields.iter().filter(|field| !field.has_default).count();

                let id = Id { file: self.file, item: records[index].0 };
                let record = Record { fields, by_name, needed, comparable, answerable };

                self.known.insert(id, Known::Record(Rc::new(record)));
            }
        }
    }

    /// The record of this file that is somewhere in a type, by its place among the others.
    fn record_in(&self, of: &Type, places: &HashMap<usize, usize>) -> Option<usize> {
        match innermost(of) {
            Type::Record(id, _) if id.file == self.file => places.get(&id.item).copied(),
            _ => None,
        }
    }

    /// Reports records that hold themselves as a whole, so that none could ever be made.
    fn report_endless(
        &mut self,
        names: &[&Name],
        fields: &[Vec<Field>],
        places: &HashMap<usize, usize>,
    ) {
        let edges: Vec<Vec<_>> = fields
            .iter()
            .map(|fields| {
                let whole = fields.iter().filter(|field| field.of.inside().is_none());

                whole.filter_map(|field| self.record_in(&field.of, places)).collect()
            })
            .collect();

        for group in graph::groups(&edges) {
            if !graph::is_cycle(&group, &edges) {
                continue;
            }

            let way = graph::way_around(group[0], &group, &edges);
            let name = names[way[0]];

            let through = if way.len() == 1 {
                String::new()
            } else {
                let others = way[1..].iter().map(|index| names[*index].text.as_str());

                format!(", through {}", all(others))
            };

            self.report(
                Code::EndlessRecord,
                name.span,
                format!("`{}` would hold another one without end{through}", name.text),
                format!("Let one of the fields be missing, as in `Option<{}>`", name.text),
            );
        }
    }

    fn fields(&mut self, record: &Name, slots: &[Slot]) -> Vec<Field> {
        let mut seen = std::collections::HashSet::new();
        let mut fields = Vec::new();

        for slot in slots {
            if !seen.insert(slot.name.text.as_str()) {
                self.report(
                    Code::Declaration,
                    slot.name.span,
                    format!("`{}` has the field `{}` already", record.text, slot.name.text),
                    "Remove one of them",
                );

                continue;
            }

            let mut of = self.type_of(&slot.annotation);

            // It would leave the function that made it, and nobody could tell whether it was seen.
            if of.can_fail() {
                self.report(
                    Code::HeldFailure,
                    slot.annotation.span,
                    format!("a record holds no failure, and `{}` could be one", slot.name.text),
                    "Handle it first, and keep what came out of it, such as an Option or a message",
                );

                of = Type::Invalid;
            }

            fields.push(Field {
                name: slot.name.text.clone(),
                of,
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
                    Code::Declaration,
                    slot.name.span,
                    format!("`{}` needs a value, and one before it does not", slot.name.text),
                    "Put the parameters with a default last",
                );
            }

            needed = index + 1;
        }

        if let Some(extra) = function.parameters.get(MAX_PARAMETERS) {
            self.report(
                Code::TooMuch,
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
        let of = self.meant(written);

        self.written.insert(std::ptr::from_ref(written), of.clone());

        of
    }

    fn meant(&mut self, written: &tree::Type) -> Type {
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
                Code::TypeArguments,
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
                    Code::TypeArguments,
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
                    Code::TypeArguments,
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

        if let Some(meaning) = self.meaning(text) {
            let Meaning::Item(id) = meaning else {
                return Type::Invalid;
            };

            let shown = Rc::from(text);

            return match self.project.modules[id.file].file.items[id.item].kind {
                ItemKind::Record(_) => Type::Record(id, shown),
                ItemKind::Enum(_) => Type::Enum(id, shown),
                _ => Type::Invalid,
            };
        }

        if is_of_language(text) {
            self.report(
                Code::NotAValue,
                name.span,
                format!("`{text}` is a type of the language and not a value"),
                instead_of_type(text),
            );

            return Type::Invalid;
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
            "Time" | "Timeout" | "Timespan" => Some("Duration"),
            "Money" | "Dollar" | "Dollars" | "USD" => Some("Usd"),
            "Euro" | "Euros" | "EUR" => Some("Eur"),
            "Pound" | "Pounds" | "GBP" => Some("Gbp"),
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

        self.report(Code::UnknownType, name.span, format!("there is no type `{text}`"), help);

        Type::Invalid
    }

    /// What a block at the top of a file is. What stands in it is not checked yet.
    fn block_kind(&mut self, block: &tree::Block) -> Type {
        if block.kind.text == "allow" {
            if let Some(Label::Name(name)) = &block.label {
                self.report(
                    Code::BlockName,
                    name.span,
                    "`allow` has no name",
                    "Write `allow { ... }`",
                );
            }

            return Type::Nothing;
        }

        let of = self.kind(&block.kind);

        if block.label.is_none() && of != Type::Invalid {
            let kind = &block.kind.text;

            self.report(
                Code::BlockName,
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

        self.report(
            Code::BlockKind,
            word.span,
            format!("there is no kind of block `{}`", word.text),
            help,
        );

        Type::Invalid
    }

    /// Checks the values in a declaration.
    pub(super) fn check_item(&mut self, item: usize) {
        let id = Id { file: self.file, item };

        match &self.tree().items[item].kind {
            ItemKind::Const(binding) => {
                self.constants.push(id);
                self.frame = Frame::constant();

                let mut of = self.binding(binding);

                if of.can_fail() {
                    self.report(
                        Code::HeldFailure,
                        binding.name.span,
                        format!(
                            "`{}` can hold a failure, and it belongs to no function",
                            binding.name.text
                        ),
                        "Handle the failure here with `else`, or do this in a function",
                    );

                    of = Type::Invalid;
                }

                // One in a circle has been given up already.
                self.known.entry(id).or_insert(Known::Value(of));
            }

            ItemKind::Function(function) => self.function(function, id),

            ItemKind::Block(block) => {
                if block.label.is_some() {
                    self.constants.push(id);
                }

                if let Some(Label::Text(text)) = &block.label {
                    self.frame = Frame::constant();
                    self.check(text, &Type::Text);
                }
            }

            ItemKind::Record(_) | ItemKind::Use(_) | ItemKind::Enum(_) => {}
        }
    }

    /// Checks the defaults of a function or a record.
    pub(super) fn check_defaults(&mut self, item: usize) {
        self.frame = Frame::constant();

        for slot in defaults_of(&self.tree().items[item].kind) {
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

            // Data has plain numbers, and nothing there says which unit is meant.
            Type::Amount(_) => false,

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

fn is_of_language(name: &str) -> bool {
    SIMPLE.iter().any(|(simple, _)| *simple == name) || HOLDERS.contains(&name)
}

/// What to write where the name of a type stands and a value is meant.
fn instead_of_type(name: &str) -> String {
    let help = match name {
        "Bool" => "Write `true` or `false`",
        "Int" => "Read one from a string with `.int()`",
        "Decimal" => "Read one from a string with `.decimal()`",
        "Duration" => "Write a number with its unit, as in `10.minutes`",
        "Tokens" => "Write a number with its unit, as in `1_000.tokens`",
        "Usd" => "Write a number with its unit, as in `5.usd`",
        "Eur" => "Write a number with its unit, as in `5.eur`",
        "Gbp" => "Write a number with its unit, as in `5.gbp`",
        "String" => "Put a value into a string, as in `\"{...}\"`",
        "Any" => "Write a value of any type",
        "List" => "Write one, as in `[1, 2]`",
        "Map" => "Write one, as in `{ \"docs\" = \"ada\" }`",
        "Option" => "Write `some(...)` or `none`",
        "Result" => "Write `ok(...)` or `failed(...)`",
        "Error" => "Make a failure with `failed(\"...\")`",
        block => return format!("Write one, as in `{} {{ ... }}`", block.to_lowercase()),
    };

    help.to_owned()
}
