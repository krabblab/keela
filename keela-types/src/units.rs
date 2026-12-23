//! Units: what follows after a number to make it an amount of something.

use keela_syntax::tree::BinaryOperator;

use crate::types::Type;

/// What an amount measures. Each currency is a kind of its own, so two of them never mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Duration,
    Tokens,
    Usd,
    Eur,
    Gbp,
}

/// A word that turns a number into an amount, as in `10.minutes`.
#[derive(Debug, PartialEq, Eq)]
pub struct Unit {
    pub name: &'static str,
    pub measure: Measure,
    /// How much one of it is, as a Decimal: seconds for a duration.
    pub size: &'static str,
}

const fn unit(name: &'static str, measure: Measure, size: &'static str) -> Unit {
    Unit { name, measure, size }
}

pub const UNITS: [Unit; 9] = [
    unit("milliseconds", Measure::Duration, "0.001"),
    unit("seconds", Measure::Duration, "1"),
    unit("minutes", Measure::Duration, "60"),
    unit("hours", Measure::Duration, "3600"),
    unit("days", Measure::Duration, "86400"),
    unit("tokens", Measure::Tokens, "1"),
    unit("usd", Measure::Usd, "1"),
    unit("eur", Measure::Eur, "1"),
    unit("gbp", Measure::Gbp, "1"),
];

impl Unit {
    pub fn named(name: &str) -> Option<&'static Self> {
        UNITS.iter().find(|unit| unit.name == name)
    }
}

impl Measure {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Duration => "Duration",
            Self::Tokens => "Tokens",
            Self::Usd => "Usd",
            Self::Eur => "Eur",
            Self::Gbp => "Gbp",
        }
    }

    /// The unit that an example shows.
    pub fn usual_unit(self) -> &'static str {
        match self {
            Self::Duration => "minutes",
            Self::Tokens => "tokens",
            Self::Usd => "usd",
            Self::Eur => "eur",
            Self::Gbp => "gbp",
        }
    }

    pub fn is_money(self) -> bool {
        matches!(self, Self::Usd | Self::Eur | Self::Gbp)
    }
}

/// What a calculation with at least one amount gives, or nothing when it has no meaning.
///
/// Amounts of one kind add up, a number makes one larger or smaller, and one divided by another is
/// how many times it fits. Tokens are counted, so only a whole number changes how many there are.
pub fn calculated(operator: BinaryOperator, left: &Type, right: &Type) -> Option<Type> {
    use BinaryOperator as Is;

    match (operator, left, right) {
        (Is::Add | Is::Subtract | Is::Remainder, Type::Amount(a), Type::Amount(b)) if a == b => {
            Some(left.clone())
        }

        (Is::Divide, Type::Amount(a), Type::Amount(b)) if a == b => Some(Type::Decimal),

        (Is::Multiply, amount @ Type::Amount(of), number)
        | (Is::Multiply, number, amount @ Type::Amount(of))
        | (Is::Divide, amount @ Type::Amount(of), number)
            if *number == Type::Int || *number == Type::Decimal && *of != Measure::Tokens =>
        {
            Some(amount.clone())
        }

        (
            Is::Less | Is::LessEqual | Is::Greater | Is::GreaterEqual,
            Type::Amount(a),
            Type::Amount(b),
        ) if a == b => Some(Type::Bool),

        _ => None,
    }
}
