//! Texts that several errors share.

use keela_syntax::Code;
use keela_syntax::tree::{Expression, ExpressionKind};

use super::Checker;
use super::bodies::unwrapped;
use super::expressions::is_shown;
use super::operators::with_unit;
use crate::types::{Kind, Type};
use crate::units::Measure;

impl Checker<'_> {
    pub(super) fn report_misfit(&mut self, expression: &Expression, of: &Type, expected: &Type) {
        let inner = unwrapped(expression);

        let help = match (of, expected) {
            _ if matches!(inner.kind, ExpressionKind::None) => {
                "Write a value, because this one is always there".to_owned()
            }

            (Type::Int, Type::Decimal) => as_decimal(expression),

            (Type::Decimal, Type::Int) => {
                "Write a whole number, or leave out its fraction with `.round()`".to_owned()
            }

            (Type::Int | Type::Decimal, Type::Amount(amount)) => with_unit(expression, of, *amount),

            (Type::Amount(amount), Type::Int) => {
                format!("Count its units, as in `(... / 1.{}).round()`", amount.usual_unit())
            }

            (Type::Amount(amount), Type::Decimal) => {
                format!("Divide it by one unit, as in `... / 1.{}`", amount.usual_unit())
            }

            (Type::Result(inner), _) if *expected == Type::Any || inner.fits(expected) => {
                "Pass a failure on with `?`, or handle it with `else`".to_owned()
            }

            (Type::Option(inner), _) if inner.fits(expected) => {
                "Say what to use when it is missing, as in `... else other`".to_owned()
            }

            (_, Type::Option(inner)) if goes_into(of, inner) => {
                "Write it as `some(...)`".to_owned()
            }

            (_, Type::Result(inner)) if of.fits(inner) => "Write it as `ok(...)`".to_owned(),

            (Type::Any, _) => format!(
                "Check it with `as {expected}`, and handle what does not fit with `?` or `else`"
            ),

            (_, Type::Word(_))
                if let ExpressionKind::Name(name) = &inner.kind
                    && self.words_with(name).is_some() =>
            {
                format!("The program has its own `{name}`, which comes first. Rename that")
            }

            (Type::Secret, _) => {
                "Its value is not known here. Only `environment` and `headers` of an `mcp`, and `token` of a `channel`, take it"
                    .to_owned()
            }

            (_, Type::Text) if is_shown(of) => "Put it into a string, as in `\"{...}\"`".to_owned(),

            (Type::Text, Type::Int) => "Read a number from it, as in `.int() else 0`".to_owned(),

            (Type::Text, Type::Decimal) => {
                "Read a number from it, as in `.decimal() else 0.0`".to_owned()
            }

            (_, Type::Bool) => "Compare it with something, as in `... == ...`".to_owned(),

            (_, Type::List(inner)) if goes_into(of, inner) => {
                "Put it in a list: `[...]`".to_owned()
            }

            _ => "Change one of the two".to_owned(),
        };

        let (mut found, mut wanted) = (a(of), a(expected));

        // Two files can each have a type with the same name.
        if found == wanted {
            found += &self.origin(of);
            wanted += &self.origin(expected);
        }

        self.report(
            Code::Mismatch,
            expression.span,
            format!("expected {wanted}, found {found}"),
            help,
        );
    }

    pub(super) fn origin(&self, of: &Type) -> String {
        let core = std::iter::successors(Some(of), |of| of.inside()).last();

        match core {
            Some(Type::Record(id, _) | Type::Enum(id, _)) => {
                format!(" of `{}`", self.project.modules[id.file].source.name())
            }

            _ => String::new(),
        }
    }
}

/// Whether a value belongs inside of an option or a list, as its one item. `Any` accepts another
/// option or list too, and then the advice to wrap it would nest them.
fn goes_into(of: &Type, inner: &Type) -> bool {
    of.fits(inner) && !(*inner == Type::Any && matches!(of, Type::Option(_) | Type::List(_)))
}

/// A type as an example, with something in the place of what is not known.
pub(super) fn filled(of: &Type) -> Type {
    match of {
        Type::Open | Type::Invalid | Type::Never => Type::Text,
        Type::List(inner) => Type::list(filled(inner)),
        Type::Map(inner) => Type::map(filled(inner)),
        Type::Option(inner) => Type::option(filled(inner)),
        Type::Result(inner) => Type::result(filled(inner)),
        other => other.clone(),
    }
}

/// A type with its article, for the middle of a message.
pub(super) fn a(of: &Type) -> String {
    let name = of.to_string();

    match of {
        Type::Nothing | Type::Function(_) => name,
        // As in "a User" and "a Unit".
        _ if name.starts_with("Us") || name.starts_with("Uni") => format!("a {name}"),
        Type::Amount(Measure::Tokens) => "Tokens".to_owned(),
        Type::Amount(_) => format!("a {name}"),
        Type::Block(Kind::Mcp) => format!("an {name}"),
        _ if name.starts_with(['A', 'E', 'I', 'O', 'U']) => format!("an {name}"),
        _ => format!("a {name}"),
    }
}

/// How an Int becomes a Decimal.
pub(super) fn as_decimal(whole: &Expression) -> String {
    match &unwrapped(whole).kind {
        ExpressionKind::Number(digits) => format!("Write `{digits}.0`"),
        _ => "Turn the Int into a Decimal with `.decimal()`".to_owned(),
    }
}

/// How to look at a failure, which can be somewhere in a value.
pub(super) fn handling(of: &Type) -> &'static str {
    match of {
        Type::List(_) => "Go through it with `for`, and look at each one",
        Type::Map(_) => "Go through its `.values()` with `for`, and look at each one",

        Type::Option(_) => {
            "Say what to do when it is missing with `else`, then look at the failure"
        }

        _ => "Pass it on with `?`, handle it with `else`, or ignore it with `_ = ...`",
    }
}

/// Values of these types as they could stand in a call.
pub(super) fn samples(types: &[Type]) -> String {
    let sample = |of: &Type| match of {
        Type::Text => "\"...\"",
        Type::Int => "1",
        Type::Decimal => "1.0",
        Type::Amount(Measure::Duration) => "1.minutes",
        Type::Amount(Measure::Tokens) => "1.tokens",
        Type::Amount(Measure::Usd) => "1.usd",
        Type::Amount(Measure::Eur) => "1.eur",
        Type::Amount(Measure::Gbp) => "1.gbp",
        Type::Bool => "true",
        Type::List(_) => "[...]",
        Type::Map(_) => "{ ... }",
        Type::Option(_) => "some(...)",
        Type::Result(_) => "ok(...)",
        _ => "...",
    };

    types.iter().map(sample).collect::<Vec<_>>().join(", ")
}

/// A small function that takes so many values.
pub(super) fn small_function(takes: usize) -> &'static str {
    if takes == 1 { "`item => ...`" } else { "`(sum, item) => ...`" }
}
