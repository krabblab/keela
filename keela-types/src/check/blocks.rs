//! Agents, setups, skills, hooks, and MCP servers, and what stands in them.

use keela_syntax::tree::{self, Block, Expression, ExpressionKind, Field, Label, Name, Piece};
use keela_syntax::{Code, Span};
use keela_target::PERMISSIONS;
use keela_target::{OptionField, OptionType};

use super::Checker;
use super::bodies::unwrapped;
use super::kind_of;
use crate::project::all;
use crate::repositories::IMPORT;
use crate::setups::{fields_of, permission_fields};
use crate::types::{Kind, Type, Words};

/// A field that a block can have.
struct Known {
    name: String,
    of: Type,
    note: String,
    /// Whether nothing can leave it out, with `optional(...)` or without.
    is_firm: bool,
}

impl<'p> Checker<'p> {
    /// What a block at the top of a file is.
    pub(super) fn block_kind(&mut self, block: &Block) -> Type {
        if block.kind.text == "allow" {
            self.allow(block);

            return Type::Nothing;
        }

        // What stands in it was read before any type could be checked.
        if block.kind.text == IMPORT {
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

    /// Checks a block with everything in it.
    pub(super) fn block(&mut self, block: &Block) -> Type {
        if let Some(Label::Text(text)) = &block.label {
            self.check(text, &Type::Text);
        }

        let of = self.kind(&block.kind);

        if of == Type::Block(Kind::Agent) {
            self.outside_uses.make_agent();
        }

        if let Type::Block(kind) = of {
            let given = self.block_fields(kind, &block.fields, None);

            for needed in fields_of(kind).iter().filter(|field| field.is_needed) {
                if !given.contains(&needed.name) {
                    self.report(
                        Code::Fields,
                        block.kind.span,
                        format!("this {} has no `{}`", kind.word(), needed.name),
                        format!("Add `{} = ...`. {}", needed.name, needed.note),
                    );
                }
            }
        } else {
            self.look_into(&block.fields);
        }

        of
    }

    /// Checks what `with` changes in a block.
    pub(super) fn change_block(&mut self, kind: Kind, fields: &[Field]) {
        let name = Known {
            name: "name".to_owned(),
            of: Type::Text,
            note: "What the changed one is called".to_owned(),
            is_firm: true,
        };

        self.block_fields(kind, fields, Some(name));
    }

    /// Checks the fields of a block, and says which ones are there.
    fn block_fields<'t>(
        &mut self,
        kind: Kind,
        fields: &'t [Field],
        name: Option<Known>,
    ) -> Vec<&'t str> {
        let mut known: Vec<_> =
            name.into_iter().chain(fields_of(kind).iter().map(Known::of_language)).collect();

        // A server needs one of them, and is nowhere without it.
        if kind == Kind::Mcp {
            for field in &mut known {
                field.is_firm |= matches!(field.name.as_str(), "run" | "url");
            }
        }

        let word = kind.word();
        let (values, blocks): (Vec<_>, Vec<_>) =
            fields.iter().partition(|field| matches!(field, Field::Value(..)));

        let given = self.values(&known, &format!("this {word}"), &values);
        let mut seen: Vec<&str> = Vec::new();

        for block in blocks {
            let Field::Block(inner) = block else {
                continue;
            };

            if seen.contains(&inner.kind.text.as_str()) {
                self.report(
                    Code::Fields,
                    inner.kind.span,
                    format!("this {word} has `{}` already", inner.kind.text),
                    "Put both into one",
                );
            }

            seen.push(&inner.kind.text);
            self.inner_block(kind, inner);
        }

        given
    }

    /// A block in an agent or another block: permissions, or what only one target has.
    fn inner_block(&mut self, around: Kind, block: &Block) {
        let name = &block.kind;
        let word = around.word();

        let has_permissions = matches!(around, Kind::Agent | Kind::Setup);
        let is_permission = PERMISSIONS.iter().any(|(kind, _)| *kind == name.text);

        let known: Vec<_> = if has_permissions && is_permission {
            // Without one of these, more would be possible.
            let is_firm = name.text != "allow";

            permission_fields()
                .iter()
                .map(|field| Known { is_firm, ..Known::of_language(field) })
                .collect()
        } else if let Some(target) =
            self.project.targets.iter().find(|target| target.name == name.text)
        {
            let options: Vec<_> = target.options_of(word).map(Known::of_target).collect();

            if options.is_empty() {
                self.report(
                    Code::BlockKind,
                    name.span,
                    format!("{} has no fields of its own for this {word}", target.title),
                    "Remove it",
                );

                self.look_into(&block.fields);

                return;
            }

            options
        } else {
            self.report_no_inner(around, name);
            self.look_into(&block.fields);

            return;
        };

        if let Some(label) = &block.label {
            let span = match label {
                Label::Name(name) => name.span,
                Label::Text(text) => text.span,
            };

            self.report(
                Code::BlockName,
                span,
                format!("`{}` has no name here", name.text),
                format!("Write `{} {{ ... }}`", name.text),
            );
        }

        let mut values = Vec::new();

        for field in &block.fields {
            match field {
                Field::Value(..) => values.push(field),

                Field::Block(deeper) => {
                    self.report(
                        Code::BlockKind,
                        deeper.kind.span,
                        format!("`{}` has no blocks inside", name.text),
                        "Write its fields as in `name = value`",
                    );

                    self.look_into(&deeper.fields);
                }
            }
        }

        self.values(&known, &format!("`{}`", name.text), &values);
    }

    fn report_no_inner(&mut self, around: Kind, name: &Name) {
        let word = around.word();

        // What stands in a list, because several agents can share one.
        let listed = kind_of(&name.text).and_then(|kind| {
            let list = Type::list(Type::Block(kind));

            fields_of(around).iter().find(|field| (field.of)() == list)
        });

        if let Some(field) = listed {
            self.report(
                Code::BlockKind,
                name.span,
                format!("`{}` stands outside of this {word}", name.text),
                format!("Move it there, and list its name: `{} = [...]`", field.name),
            );

            return;
        }

        let permissions = PERMISSIONS.iter().map(|(name, _)| *name);
        let permissions = permissions.filter(|_| matches!(around, Kind::Agent | Kind::Setup));
        let targets = self.project.targets.iter();
        let targets = targets.filter(|target| target.options_of(word).next().is_some());
        let names: Vec<_> = permissions.chain(targets.map(|target| target.name.as_str())).collect();

        let help = self.suggest(&name.text, names.iter().copied()).unwrap_or_else(|| {
            if names.is_empty() {
                format!("Write the fields of the {word} as in `name = value`")
            } else {
                format!("It can have {}", all(names.into_iter()))
            }
        });

        self.report(
            Code::BlockKind,
            name.span,
            format!("there is no block `{}` in this {word}", name.text),
            help,
        );
    }

    fn values<'t>(&mut self, known: &[Known], owner: &str, fields: &[&'t Field]) -> Vec<&'t str> {
        let mut given: Vec<&str> = Vec::new();

        for field in fields {
            let Field::Value(name, value) = field else {
                continue;
            };

            let inner = self.without_optional(value);

            let Some(field) = known.iter().find(|known| known.name == name.text) else {
                // The value says more once it is known which field was meant.
                match self.report_no_block_field(known, owner, name) {
                    Some(meant) => self.check(inner, &meant.of),
                    None => self.value(inner, None),
                };

                continue;
            };

            if given.contains(&name.text.as_str()) {
                self.report(
                    Code::Fields,
                    name.span,
                    format!("`{}` has a value already", name.text),
                    "Remove one of them",
                );
            }

            if field.is_firm && !std::ptr::eq(inner, value) {
                self.report(
                    Code::Unsuited,
                    value.span,
                    format!("`{}` cannot be optional in {owner}", name.text),
                    "Write only what is inside of `optional(...)`",
                );
            }

            given.push(&name.text);
            self.check(inner, &field.of);
        }

        given
    }

    /// Says that there is no such field, and gives the one that was probably meant.
    fn report_no_block_field<'k>(
        &mut self,
        known: &'k [Known],
        owner: &str,
        name: &Name,
    ) -> Option<&'k Known> {
        // What other tools call the same things.
        let familiar = match name.text.as_str() {
            "prompt" | "system_prompt" | "content" => "instructions",
            "mcp_servers" | "servers" => "mcp",
            "subagents" => "agents",
            "command" | "cmd" => "run",
            "env" => "environment",
            "event" | "when" => "on",
            "time" | "time_limit" => "timeout",
            "cost" => "budget",
            _ => "",
        };

        let names = || known.iter().map(|field| field.name.as_str());
        let field = known.iter().find(|field| field.name == familiar);
        let close = self.closest(&name.text, names());

        let help = match (field, close) {
            (Some(field), _) => format!("Write `{}`. {}", field.name, field.note),
            (None, Some(close)) => format!("Did you mean `{close}`?"),

            (None, None) if name.text == "name" => {
                "Write it before the `{`, as in `agent reviewer {`".to_owned()
            }

            (None, None) => match owner.strip_prefix("this ") {
                Some(kind) => {
                    format!("It can have {}. `keela explain {kind}` shows them", all(names()))
                }

                None => format!("It can have {}", all(names())),
            },
        };

        self.report(
            Code::NoField,
            name.span,
            format!("{owner} has no field `{}`", name.text),
            help,
        );

        field.or_else(|| known.iter().find(|field| Some(field.name.as_str()) == close))
    }

    /// The value inside of `optional(...)`, or the value itself.
    fn without_optional<'t>(&mut self, value: &'t Expression) -> &'t Expression {
        if !self.is_free("optional") {
            return value;
        }

        optional(value).unwrap_or(value)
    }

    /// `secret("API_TOKEN")`, which stands for a value that only the machine knows that applies it.
    pub(super) fn secret(&mut self, arguments: &[Expression], span: Span) -> Type {
        let name = match arguments {
            [argument] => match &unwrapped(argument).kind {
                ExpressionKind::Text(pieces) => match pieces.as_slice() {
                    [Piece::Text(text, _)] => Some(text),
                    _ => None,
                },

                _ => None,
            },

            _ => None,
        };

        let Some(name) = name else {
            self.report(
                Code::Unsuited,
                span,
                "a secret is named by one text that is written out, so that everybody can see it",
                "Write it as in `secret(\"API_TOKEN\")`",
            );

            self.look_at(arguments);

            return Type::Invalid;
        };

        if !is_variable(name) {
            // What stands there could be the secret itself, so the message does not repeat it.
            self.report(
                Code::Unsuited,
                span,
                "this is no name of a secret, and its value does not belong here",
                "Use capital letters, digits, and `_`, as in `secret(\"API_TOKEN\")`",
            );

            return Type::Invalid;
        }

        Type::Secret
    }

    /// A word where one is expected, such as `read` in `tools`.
    pub(super) fn word(&mut self, words: Words, name: &str, span: Span) -> Type {
        let known = self.project.words(words);

        if known.contains(&name) {
            return Type::Word(words);
        }

        let noun = words.noun();

        let help = self.suggest(name, known.iter().copied()).unwrap_or_else(|| {
            if words == Words::Target {
                "Each target needs its plugin, which `keela target add PROGRAM` installs. \
                 `keela target list` shows what is there"
                    .to_owned()
            } else if known.is_empty() {
                format!("There is no {noun} here yet")
            } else {
                format!("There is {}", all(known.into_iter()))
            }
        });

        self.report(Code::UnknownName, span, format!("there is no {noun} `{name}`"), help);

        Type::Invalid
    }

    /// What a word belongs to that stands where nothing says so.
    pub(super) fn words_with(&self, name: &str) -> Option<Words> {
        [Words::Tool, Words::Event, Words::Target]
            .into_iter()
            .find(|words| self.project.words(*words).contains(&name))
    }

    pub(super) fn report_word_alone(&mut self, words: Words, name: &str, span: Span) {
        let of = words.type_name();

        self.report(
            Code::UnknownName,
            span,
            format!("nothing here says that `{name}` is the {} of this name", words.noun()),
            format!("Say so, as in `const name: List<{of}> = [{name}]`"),
        );
    }
}

/// What `optional(...)` holds, if this is it.
pub fn optional(value: &tree::Expression) -> Option<&tree::Expression> {
    let ExpressionKind::Call(function, arguments) = &unwrapped(value).kind else {
        return None;
    };

    match (&function.kind, arguments.as_slice()) {
        (ExpressionKind::Name(name), [inner]) if name == "optional" => Some(inner),
        _ => None,
    }
}

/// Whether an environment can have a variable of this name.
fn is_variable(name: &str) -> bool {
    const LONGEST: usize = 100;

    name.len() <= LONGEST
        && name.starts_with(|first: char| first.is_ascii_uppercase() || first == '_')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

impl Known {
    fn of_language(field: &crate::BlockField) -> Self {
        Self {
            name: field.name.to_owned(),
            of: (field.of)(),
            note: field.note.to_owned(),
            is_firm: field.is_needed,
        }
    }

    fn of_target(option: &OptionField) -> Self {
        let of = match option.takes {
            OptionType::Bool => Type::Bool,
            OptionType::Int => Type::Int,
            OptionType::Text | OptionType::Choice(_) => Type::Text,
            OptionType::TextList => Type::list(Type::Text),
            OptionType::TextMap => Type::map(Type::Secret),
        };

        Self { name: option.name.clone(), of, note: option.note.clone(), is_firm: false }
    }
}
