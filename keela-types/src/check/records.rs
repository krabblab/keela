//! Records, blocks, and the fields of both.

use std::collections::HashSet;
use std::rc::Rc;

use keela_syntax::Code;
use keela_syntax::tree::{Block, Expression, ExpressionKind, Field, Label, Name};

use super::calls::{called_like, has_method};
use super::mentions::{all_names, all_names_of};
use super::messages::a;
use super::{Checker, Known, Meaning, Record};
use crate::project::all;
use crate::types::Type;
use crate::units::{Measure, UNITS, Unit};

impl Checker<'_> {
    pub(super) fn record(&mut self, name: &Name, fields: &[Field]) -> Type {
        let of = self.named_type(name);

        let Some(record) = self.fields_of(&of) else {
            if of != Type::Invalid {
                self.report(
                    Code::Fields,
                    name.span,
                    format!("`{}` is an enum, so it has no fields", name.text),
                    format!("Take one of its values, as in `{}.value`", name.text),
                );
            }

            self.look_into(fields);

            return Type::Invalid;
        };

        let given = self.set_fields(&record, &of, fields);

        let needed = given.iter().filter(|index| !record.fields[**index].has_default).count();

        if needed < record.needed && !self.is_full() {
            self.report_missing(name, &record, &given);
        }

        of
    }

    fn report_missing(&mut self, name: &Name, record: &Record, given: &HashSet<usize>) {
        let missing: Vec<_> = record
            .fields
            .iter()
            .enumerate()
            .filter(|(index, field)| !field.has_default && !given.contains(index))
            .map(|(_, field)| field.name.as_str())
            .collect();

        self.report(
            Code::Fields,
            name.span,
            format!("this `{}` has no {}", name.text, all(missing.iter().copied())),
            format!(
                "Add it, as in `{} = ...`, or give it a default in the record",
                missing.first().copied().unwrap_or_default()
            ),
        );
    }

    pub(super) fn fields_of(&self, of: &Type) -> Option<Rc<Record>> {
        let Type::Record(id, _) = of else {
            return None;
        };

        match self.known(*id) {
            Some(Known::Record(record)) => Some(record.clone()),
            _ => None,
        }
    }

    /// Checks the values that are given to fields, and says which fields they are.
    pub(super) fn set_fields(
        &mut self,
        record: &Record,
        of: &Type,
        fields: &[Field],
    ) -> HashSet<usize> {
        let mut given = HashSet::new();

        for field in fields {
            let (name, value) = match field {
                Field::Value(name, value) => (name, value),

                Field::Block(block) => {
                    self.report(
                        Code::Fields,
                        block.kind.span,
                        format!("a record has no blocks, and `{}` begins one", block.kind.text),
                        format!("Write `{} = ...`", block.kind.text),
                    );

                    continue;
                }
            };

            let Some(&index) = record.by_name.get(&name.text) else {
                self.report_no_field(of, record, name);
                self.value(value, None);
                continue;
            };

            if !given.insert(index) {
                self.report(
                    Code::Fields,
                    name.span,
                    format!("`{}` has a value already", name.text),
                    "Remove one of them",
                );
            }

            self.check(value, &record.fields[index].of);
        }

        given
    }

    pub(super) fn report_no_field(&mut self, of: &Type, record: &Record, name: &Name) {
        let names = record.fields.iter().map(|field| field.name.as_str());

        let help = self.suggest(&name.text, names.clone()).unwrap_or_else(|| {
            if record.fields.is_empty() {
                "It has no fields".to_owned()
            } else {
                format!("It has {}", all(names))
            }
        });

        self.report(
            Code::NoField,
            name.span,
            format!("{} has no field `{}`", a(of), name.text),
            help,
        );
    }

    /// Checks values whose place could not be understood, for the mistakes inside of them.
    pub(super) fn look_into(&mut self, fields: &[Field]) {
        for field in fields {
            if let Field::Value(_, value) = field {
                self.value(value, None);
            }
        }
    }

    fn look_at_local(&mut self, name: &str) {
        if let Some(local) = self.locals.get_mut(name) {
            local.used = true;
        }
    }

    /// Counts the names in an expression that is not checked as looked at, because nobody can say
    /// that they are not.
    pub(super) fn skip(&mut self, expression: &Expression) {
        all_names(expression, &mut |name, _| self.look_at_local(name));
    }

    fn skip_fields(&mut self, fields: &[Field]) {
        all_names_of(fields, &mut |name, _| self.look_at_local(name));
    }

    /// A block that is a value. What stands in it is not checked yet.
    pub(super) fn block(&mut self, block: &Block) -> Type {
        if let Some(Label::Text(text)) = &block.label {
            self.check(text, &Type::Text);
        }

        // Whoever checks them later sees the failures in them, so they count as looked at.
        self.skip_fields(&block.fields);

        self.kind(&block.kind)
    }

    pub(super) fn member(&mut self, target: &Expression, name: &Name) -> Type {
        match &target.kind {
            ExpressionKind::TypeName(text) => {
                let of = self.named_type(&Name { text: text.clone(), span: target.span });

                if let Some(choices) = self.choices(&of) {
                    self.choice(&choices, &of, name);
                } else if of != Type::Invalid {
                    self.report(
                        Code::NotAValue,
                        target.span,
                        format!("`{text}` is a type, and only a value of it has fields"),
                        format!("Make one first, as in `{text} {{ ... }}`"),
                    );

                    return Type::Invalid;
                }

                of
            }

            ExpressionKind::Name(text) if self.file_named(text).is_some() => {
                let id = self.file_named(text).and_then(|file| self.exported(file, name));

                id.map_or(Type::Invalid, |id| {
                    self.outside_uses.mention(id, name.span);
                    self.item(id)
                })
            }

            _ => {
                let of = self.value(target, None);

                self.field_of(&of, name)
            }
        }
    }

    /// The file that a name stands for, if it is one.
    pub(super) fn file_named(&self, name: &str) -> Option<usize> {
        match self.meaning(name) {
            Some(Meaning::File(file)) if !self.locals.contains_key(name) => Some(file),
            _ => None,
        }
    }

    pub(super) fn field_of(&mut self, of: &Type, name: &Name) -> Type {
        if let Some(record) = self.fields_of(of) {
            return match record.by_name.get(&name.text) {
                Some(index) => record.fields[*index].of.clone(),

                None => {
                    self.report_no_field(of, &record, name);
                    Type::Invalid
                }
            };
        }

        if matches!(of, Type::Int | Type::Decimal) && !has_method(of, &name.text) {
            return self.unit(of, name);
        }

        let help = match of {
            Type::Invalid | Type::Never | Type::Open => return Type::Invalid,
            Type::Error if matches!(name.text.as_str(), "message" | "place") => return Type::Text,

            Type::Error => "It has `message` and `place`".to_owned(),

            Type::Answer(answer) => {
                if let Some((_, of)) = answer.field(&name.text) {
                    return of;
                }

                format!("It has {}", all(answer.fields().iter().map(|(name, _)| *name)))
            }

            Type::Any => "Check what it is first, with `as`".to_owned(),
            Type::Option(_) => "It can be missing. Say what to do then, with `else`".to_owned(),
            Type::Result(_) => "It can be a failure. Pass it on with `?` first".to_owned(),

            Type::Amount(_) if Unit::named(&name.text).is_some() => {
                "It has a unit already".to_owned()
            }

            _ if has_method(of, &name.text) => {
                format!("Call it with parentheses: `{}`", called_like(of, &name.text))
            }

            _ => self.methods_help(of, &name.text),
        };

        self.report(
            Code::NoField,
            name.span,
            format!("{} has no field `{}`", a(of), name.text),
            help,
        );

        Type::Invalid
    }

    /// A number with a unit after it.
    fn unit(&mut self, of: &Type, name: &Name) -> Type {
        if let Some(unit) = Unit::named(&name.text) {
            if unit.measure == Measure::Tokens && *of == Type::Decimal {
                self.report(
                    Code::Unsuited,
                    name.span,
                    "tokens are counted, and this is a Decimal",
                    "Write a whole number, or leave out its fraction with `.round()`",
                );

                return Type::Invalid;
            }

            return Type::Amount(unit.measure);
        }

        // What people write for the same units.
        let familiar = match name.text.as_str() {
            "ms" | "millis" | "millisecond" => "milliseconds",
            "s" | "sec" | "secs" | "second" => "seconds",
            "m" | "min" | "mins" | "minute" => "minutes",
            "h" | "hour" => "hours",
            "d" | "day" => "days",
            "token" => "tokens",
            "dollar" | "dollars" => "usd",
            "euro" | "euros" => "eur",
            "pound" | "pounds" => "gbp",
            _ => "",
        };

        let names = UNITS.iter().map(|unit| unit.name);

        let help = if familiar.is_empty() {
            self.suggest(&name.text, names.clone()).unwrap_or_else(|| {
                format!("The units are {}", names.collect::<Vec<_>>().join(", "))
            })
        } else {
            format!("Write `{familiar}`")
        };

        self.report(
            Code::NoField,
            name.span,
            format!("{} has no field or unit `{}`", a(of), name.text),
            help,
        );

        Type::Invalid
    }

    pub(super) fn with(&mut self, inner: &Expression, fields: &[Field]) -> Type {
        let of = self.value(inner, None);

        if let Some(record) = self.fields_of(&of) {
            self.set_fields(&record, &of, fields);

            return of;
        }

        // The fields of a block are not checked yet.
        if matches!(of, Type::Block(_) | Type::Invalid | Type::Never) {
            self.skip_fields(fields);
        } else {
            self.report(
                Code::Unsuited,
                inner.span,
                format!("`with` changes fields, and {} has none", a(&of)),
                "Use it with a record or an agent",
            );

            self.look_into(fields);
        }

        of
    }
}
