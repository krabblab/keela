//! Choosing between cases, and whether each possible value has one.

use std::collections::{HashMap, HashSet};

use keela_syntax::tree::{Arm, Expression, Name, Pattern, PatternKind};
use keela_syntax::{Code, Span};

use super::bodies::{Role, Want, value_span};
use super::messages::a;
use super::{Checker, Enum, Known};
use crate::types::Type;

/// Which values the arms so far fit.
#[derive(Debug, Default)]
struct Cover {
    everything: bool,
    /// Single values, as they are written.
    values: HashSet<String>,
    /// What stands inside of `some`, `ok`, and `failed`.
    inside: HashMap<&'static str, Cover>,
}

impl Checker<'_> {
    pub(super) fn fit_one(&mut self, value: &Expression, arms: &[Arm], want: Want<'_>) -> Type {
        let of = self.value(value, None);
        let mut cover = Cover::default();
        let mut given = Vec::new();

        for arm in arms {
            let result = self.scope(|checker| {
                for pattern in &arm.patterns {
                    let alone = arm.patterns.len() == 1;

                    if !checker.pattern(pattern, &of, &mut cover, alone) {
                        checker.report(
                            Code::Unreachable,
                            pattern.span,
                            "nothing gets here, because the patterns before it fit all of this",
                            "Remove it, or move it up",
                        );
                    }
                }

                checker.body(&arm.body, want)
            });

            given.push((result, value_span(&arm.body)));
        }

        if !matches!(of, Type::Invalid | Type::Never)
            && let Some(missing) = self.missing(&cover, &of)
        {
            let help = if missing == "_" {
                "Add `_ => ...` for everything else".to_owned()
            } else {
                format!("Add `{missing} => ...`, or `_ => ...` for everything else")
            };

            let message = if missing == "_" {
                format!("this does not cover every {of}")
            } else {
                format!("this does not cover `{missing}`")
            };

            self.report(Code::Uncovered, value.span, message, help);
        }

        self.one_of(given, want)
    }

    /// The type that several branches share.
    pub(super) fn one_of(&mut self, given: Vec<(Type, Span)>, want: Want<'_>) -> Type {
        // Nothing goes on when no branch does.
        let mut shared = Type::Never;

        for (of, span) in given {
            if let (Want::Nothing, false) = (want, of == Type::Never) {
                shared = Type::Nothing;
                continue;
            }

            match shared.join(&of) {
                Some(joined) => shared = joined,

                None => {
                    self.report(
                        Code::Mismatch,
                        span,
                        format!("this gives {}, and an earlier case {}", a(&of), a(&shared)),
                        "Give the same type in every case",
                    );
                }
            }
        }

        shared
    }

    /// Checks a pattern, names what it takes out, and says whether it fits anything new.
    fn pattern(&mut self, pattern: &Pattern, of: &Type, cover: &mut Cover, alone: bool) -> bool {
        let new = !self.is_covered(cover, of);

        let written = match &pattern.kind {
            PatternKind::Anything => {
                cover.everything = true;

                return new;
            }

            PatternKind::Name(text)
                if let Type::Word(words) = of
                    && self.is_free(text)
                    && self.project.words(*words).contains(&text.as_str()) =>
            {
                text.clone()
            }

            // It would be a new name, and fit everything.
            PatternKind::Name(text)
                if let Type::Word(words) = of
                    && let Some(word) =
                        self.closest(text, self.project.words(*words).into_iter()) =>
            {
                self.report(
                    Code::Pattern,
                    pattern.span,
                    format!("there is no {} `{text}`", words.noun()),
                    format!("Did you mean `{word}`? Write `_` for everything else"),
                );

                cover.everything = true;

                return true;
            }

            PatternKind::Name(text) => {
                let name = Name { text: text.clone(), span: pattern.span };

                if !alone {
                    self.report(
                        Code::Pattern,
                        pattern.span,
                        format!("`{text}` would have no value when another pattern fits"),
                        "Write `_`, or give each pattern its own arm",
                    );
                } else if *of == Type::Nothing {
                    self.report(
                        Code::Pattern,
                        pattern.span,
                        "there is no value here to name",
                        "Write `_`",
                    );
                } else {
                    self.name(&name, of.clone(), Role::Part);
                }

                cover.everything = true;

                return new;
            }

            PatternKind::Inside(maker, inner) => {
                return self.inside(maker, inner, of, cover, alone) && new;
            }

            PatternKind::None => match of {
                Type::Option(_) | Type::Invalid | Type::Never => "none".to_owned(),
                other => return self.never_fits(pattern, "`none`", other),
            },

            PatternKind::Bool(value) => match of {
                Type::Bool | Type::Invalid | Type::Never => value.to_string(),
                other => return self.never_fits(pattern, "a Bool", other),
            },

            PatternKind::Text(text) => match of {
                Type::Text | Type::Invalid | Type::Never => text.clone(),
                other => return self.never_fits(pattern, "a String", other),
            },

            PatternKind::Number(digits) => match (of, digits.contains('.')) {
                (Type::Int, false) => {
                    self.whole_number(digits, pattern.span);
                    plain_number(digits)
                }

                (Type::Decimal, true) => {
                    self.fraction(digits, pattern.span);
                    plain_number(digits)
                }

                (Type::Invalid | Type::Never, _) => plain_number(digits),
                (other, true) => return self.never_fits(pattern, "a Decimal", other),
                (other, false) => return self.never_fits(pattern, "an Int", other),
            },

            PatternKind::Value(name, value) => {
                let named = self.named_type(name);

                let Some(choices) = self.choices(&named) else {
                    if named != Type::Invalid {
                        self.report(
                            Code::Pattern,
                            name.span,
                            format!("`{}` is not an enum, so it has no values", name.text),
                            "Take a record apart by its fields after `=>`",
                        );
                    }

                    return true;
                };

                let known = self.choice(&choices, &named, value);

                if !named.fits(of) {
                    return self.never_fits(pattern, &a(&named), of);
                }

                // It takes nothing away from the values that are there.
                if !known {
                    return true;
                }

                value.text.clone()
            }
        };

        // A value of a type with an error could be anything.
        cover.values.insert(written) && new || matches!(of, Type::Invalid | Type::Never)
    }

    fn inside(
        &mut self,
        maker: &Name,
        pattern: &Pattern,
        of: &Type,
        cover: &mut Cover,
        alone: bool,
    ) -> bool {
        let (key, inner) = match (maker.text.as_str(), of) {
            ("some", Type::Option(inner)) => ("some", inner.as_ref().clone()),
            ("ok", Type::Result(inner)) => ("ok", inner.as_ref().clone()),
            ("failed", Type::Result(_)) => ("failed", Type::Error),

            ("some" | "ok" | "failed", Type::Invalid | Type::Never) => ("some", Type::Invalid),

            ("some" | "ok" | "failed", other) => {
                let what = if maker.text == "some" { "an Option" } else { "a Result" };

                let whole = Pattern { kind: PatternKind::Anything, span: maker.span };

                return self.never_fits(&whole, what, other);
            }

            (other, _) => {
                self.report(
                    Code::Pattern,
                    maker.span,
                    format!("no pattern is called `{other}`"),
                    "Patterns with parentheses are `some(...)`, `ok(...)`, and `failed(...)`",
                );

                return true;
            }
        };

        self.pattern(pattern, &inner, cover.inside.entry(key).or_default(), alone)
    }

    fn never_fits(&mut self, pattern: &Pattern, what: &str, of: &Type) -> bool {
        let help = match of {
            Type::Option(_) => "Patterns for it are `some(...)` and `none`".to_owned(),
            Type::Result(_) => "Patterns for it are `ok(...)` and `failed(...)`".to_owned(),
            Type::Bool => "Patterns for it are `true` and `false`".to_owned(),
            Type::Int => "Write a whole number, as in `1`".to_owned(),
            Type::Text => "Write a string, as in `\"...\"`".to_owned(),
            Type::Decimal => "Write its number with a dot, as in `1.0`".to_owned(),
            Type::Enum(_, name) => format!("Patterns for it look like `{name}.value`"),
            Type::List(_) => "Compare its `.length()`, or take an item with `.first()`".to_owned(),
            _ => "Use a name to fit any value".to_owned(),
        };

        self.report(
            Code::Pattern,
            pattern.span,
            format!("this fits {what}, and the value is {}", a(of)),
            help,
        );

        true
    }

    /// A pattern for a value that no arm fits.
    fn missing(&self, cover: &Cover, of: &Type) -> Option<String> {
        if cover.everything {
            return None;
        }

        let nothing = Cover::default();

        let within = |maker: &'static str, inner: &Type| {
            let cover = cover.inside.get(maker).unwrap_or(&nothing);

            self.missing(cover, inner).map(|missing| format!("{maker}({missing})"))
        };

        match of {
            Type::Bool => ["true", "false"]
                .into_iter()
                .find(|value| !cover.values.contains(*value))
                .map(str::to_owned),

            Type::Enum(_, name) => {
                let choices = self.choices(of)?;

                let left = choices.values.iter().find(|value| !cover.values.contains(*value));

                left.map(|value| format!("{name}.{value}"))
            }

            Type::Option(inner) => within("some", inner)
                .or_else(|| (!cover.values.contains("none")).then(|| "none".to_owned())),

            Type::Result(inner) => within("ok", inner).or_else(|| within("failed", &Type::Error)),

            _ => Some("_".to_owned()),
        }
    }

    /// Whether the arms fit every value. It is asked for each pattern, so it only counts.
    fn is_covered(&self, cover: &Cover, of: &Type) -> bool {
        let within = |maker: &str, inner: &Type| {
            cover.inside.get(maker).is_some_and(|cover| self.is_covered(cover, inner))
        };

        cover.everything
            || match of {
                Type::Bool => cover.values.len() >= 2,

                Type::Enum(..) => self
                    .choices(of)
                    .is_some_and(|choices| cover.values.len() >= choices.values.len()),

                Type::Option(inner) => within("some", inner) && !cover.values.is_empty(),
                Type::Result(inner) => within("ok", inner) && within("failed", &Type::Error),
                _ => false,
            }
    }

    pub(super) fn choices(&self, of: &Type) -> Option<std::rc::Rc<Enum>> {
        let Type::Enum(id, _) = of else {
            return None;
        };

        match self.known(*id) {
            Some(Known::Enum(choices)) => Some(choices.clone()),
            _ => None,
        }
    }

    /// Reports a value that an enum does not have, and says whether it has it.
    pub(super) fn choice(&mut self, choices: &Enum, of: &Type, value: &Name) -> bool {
        if choices.known.contains(&value.text) {
            return true;
        }

        let names = choices.values.iter().map(String::as_str);

        let help = self
            .suggest(&value.text, names.clone())
            .unwrap_or_else(|| format!("It has {}", crate::project::all(names)));

        self.report(
            Code::Pattern,
            value.span,
            format!("`{of}` has no value `{}`", value.text),
            help,
        );
        false
    }
}

/// A number written in one way only, so that `1.50` and `1.5` are the same.
fn plain_number(digits: &str) -> String {
    let (sign, digits) = digits.strip_prefix('-').map_or(("", digits), |rest| ("-", rest));

    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let whole = whole.trim_start_matches('0');
    let part = part.trim_end_matches('0');

    if whole.is_empty() && part.is_empty() {
        "0".to_owned()
    } else {
        format!("{sign}{whole}.{part}")
    }
}
