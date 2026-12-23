//! Numbers with a unit: durations, tokens, and money.
//!
//! The checker lets only those meet that go together. An amount is a Decimal in the first unit of
//! its kind, and no currency ever turns into another.

use std::fmt;
use std::ops::Neg;
use std::time::{Duration, Instant};

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

use crate::decimal;
use crate::numbers::{decimal_in, hold_number};
use crate::state::{Host, Outcome, Ref, hold, reserve, wrong};
use crate::stop::{Stop, Why};
use crate::value::{Node, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    /// In seconds.
    Duration,
    Tokens,
    Usd,
    Eur,
    Gbp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Amount {
    pub of: Measure,
    pub value: Decimal,
}

/// How many digits an amount has behind the dot. It is far less than any price or clock has, and it
/// leaves room to add up what is left of a division.
const DIGITS: u32 = 12;

/// The units of a duration from the longest to the shortest, in milliseconds.
const UNITS: [(i64, &str); 5] = [
    (86_400_000, "day"),
    (3_600_000, "hour"),
    (60_000, "minute"),
    (1_000, "second"),
    (1, "millisecond"),
];

impl Measure {
    const ALL: [Self; 5] = [Self::Duration, Self::Tokens, Self::Usd, Self::Eur, Self::Gbp];

    /// The one that compiled code means by its number.
    pub(crate) fn numbered(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|measure| *measure as u32 == number)
    }
}

impl Amount {
    /// When a duration that begins now is over, unless there is nothing of it.
    pub fn until(self) -> Option<Instant> {
        let seconds = self.value.to_f64().filter(|seconds| *seconds > 0.0)?;
        let time = Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX);
        let now = Instant::now();

        // Nobody waits for centuries, and more has no place in the clock.
        Some(now.checked_add(time).unwrap_or(now + Duration::from_secs(1 << 32)))
    }

    pub fn times(self, number: Decimal) -> Outcome<Self> {
        let value = decimal::multiply_to(self.value, number, DIGITS);

        Ok(Self { value: value.ok_or_else(too_long)?, ..self })
    }

    /// Divides by something that is not zero. There is no half of a token, so what is left of them
    /// is left out, as it is when an Int is divided.
    fn divided(self, number: Decimal) -> Outcome<Self> {
        let value = if self.of == Measure::Tokens {
            decimal::remainder(self.value, number)
                .and_then(|rest| decimal::add(self.value, -rest))
                .and_then(|whole| decimal::divide(whole, number))
        } else {
            decimal::divide_to(self.value, number, DIGITS)
        };

        Ok(Self { value: value.ok_or_else(too_long)?, ..self })
    }

    /// What it is, for the middle of a message.
    pub fn described(self) -> &'static str {
        match self.of {
            Measure::Duration => "a Duration",
            Measure::Tokens => "Tokens",
            Measure::Usd => "a Usd",
            Measure::Eur => "a Eur",
            Measure::Gbp => "a Gbp",
        }
    }
}

impl Neg for Amount {
    type Output = Self;

    fn neg(self) -> Self {
        Self { value: -self.value, ..self }
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.value.normalize();

        let currency = match self.of {
            Measure::Duration => return show_duration(value, out),
            Measure::Tokens => return write!(out, "{value} token{}", plural(value)),
            Measure::Usd => "USD",
            Measure::Eur => "EUR",
            Measure::Gbp => "GBP",
        };

        // Money has two digits behind the dot, and more only when they say something.
        let digits = value.scale().max(2) as usize;

        write!(out, "{value:.digits$} {currency}")
    }
}

/// Shows a duration in the longest unit that makes it a whole number.
fn show_duration(seconds: Decimal, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    let in_milliseconds = decimal::multiply(seconds, Decimal::ONE_THOUSAND);

    let whole = in_milliseconds.filter(|value| !value.is_zero()).and_then(|value| {
        UNITS.iter().find_map(|(size, name)| {
            let size = Decimal::from(*size);
            let fits = decimal::remainder(value, size)?.is_zero();

            fits.then(|| decimal::divide(value, size)).flatten().map(|count| (count, *name))
        })
    });

    let (count, name) = whole.unwrap_or((seconds, "second"));

    write!(out, "{count} {name}{}", plural(count))
}

fn plural(count: Decimal) -> &'static str {
    if count.abs() == Decimal::ONE { "" } else { "s" }
}

/// Calculates with at least one amount.
pub(crate) fn calculate(host: &mut Host<'_>, name: &str, a: &Value, b: &Value) -> Outcome<Ref> {
    match (name, a, b) {
        (_, Value::Amount(a), Value::Amount(b)) if a.of.of == b.of.of => {
            let (of, a, b) = (a.of.of, a.of.value, b.of.value);

            if matches!(name, "divide" | "remainder") && b.is_zero() {
                return Err(Stop::because(Why::DividedByZero));
            }

            let value = match name {
                "add" => decimal::add(a, b),
                "subtract" => decimal::add(a, -b),
                "remainder" => decimal::remainder(a, b),
                "divide" => return hold_number(host, decimal::divide(a, b).ok_or_else(too_long)?),
                _ => return Err(wrong("two amounts were multiplied")),
            };

            hold_amount(host, Amount { of, value: value.ok_or_else(too_long)? })
        }

        ("multiply", Value::Amount(amount), number) => {
            let product = amount.of.times(decimal_in(number)?)?;

            hold_amount(host, product)
        }

        ("multiply", number, amount @ Value::Amount(_)) => calculate(host, name, amount, number),

        ("divide", Value::Amount(amount), number) => {
            let number = decimal_in(number)?;

            if number.is_zero() {
                return Err(Stop::because(Why::DividedByZero));
            }

            hold_amount(host, amount.of.divided(number)?)
        }

        _ => Err(wrong("two amounts of one kind were expected")),
    }
}

fn too_long() -> wasmtime::Error {
    Stop::because(Why::TooManyDigits)
}

pub(crate) fn hold_amount(host: &mut Host<'_>, amount: Amount) -> Outcome<Ref> {
    let charge = reserve(host, size_of::<Node<Amount>>())?;

    hold(host, Value::Amount(Node::new(amount, 0, charge)))
}
