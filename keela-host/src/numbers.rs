//! Calculating with Decimals.
//!
//! An Int is calculated by the processor, and only turned into other values here.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use wasmtime::Linker;

use crate::amounts::{self, Amount, Measure};
use crate::decimal::{self, Calculation};
use crate::operations::MODULE;
use crate::state::{Host, Outcome, Ref, State, hold, option, reserve, take, wrong};
use crate::stop::{Stop, Why};
use crate::texts::read;
use crate::value::{Node, Value};

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    let calculations = [
        ("add", decimal::add as Calculation),
        ("subtract", |a, b| decimal::add(a, -b)),
        ("multiply", decimal::multiply),
        ("divide", decimal::divide),
        ("remainder", decimal::remainder),
    ];

    for (name, calculate) in calculations {
        let divides = matches!(name, "divide" | "remainder");

        linker.func_wrap(MODULE, name, move |mut host: Host<'_>, a: Ref, b: Ref| {
            let (a, b) = match (take(&host, a)?, take(&host, b)?) {
                (Value::Decimal(a), Value::Decimal(b)) => (a.of, b.of),
                (a, b) => return amounts::calculate(&mut host, name, &a, &b),
            };

            if divides && b.is_zero() {
                return Err(Stop::because(Why::DividedByZero));
            }

            let result = calculate(a, b).ok_or_else(|| Stop::because(Why::TooManyDigits))?;

            hold_number(&mut host, result)
        })?;
    }

    linker.func_wrap(MODULE, "negate", |mut host: Host<'_>, value: Ref| {
        match take(&host, value)? {
            Value::Amount(amount) => amounts::hold_amount(&mut host, -amount.of),

            value => {
                let value = decimal_in(&value)?;

                hold_number(&mut host, -value)
            }
        }
    })?;

    linker.func_wrap(MODULE, "amount", |mut host: Host<'_>, count: Ref, unit: Ref, of: u32| {
        let (count, unit) = (number(&host, count)?, number(&host, unit)?);
        let of = Measure::numbered(of).ok_or_else(|| wrong("no such amount"))?;

        amounts::hold_amount(&mut host, Amount { of, value: unit }.times(count)?)
    })?;

    // Less than zero, zero, or more, as the first is to the second.
    linker.func_wrap(MODULE, "compare", |host: Host<'_>, a: Ref, b: Ref| {
        let (a, b) = match (take(&host, a)?, take(&host, b)?) {
            (Value::Amount(a), Value::Amount(b)) if a.of.of == b.of.of => (a.of.value, b.of.value),
            (a, b) => (decimal_in(&a)?, decimal_in(&b)?),
        };

        Ok(a.cmp(&b) as i32)
    })?;

    linker.func_wrap(MODULE, "int_decimal", |mut host: Host<'_>, value: i64| {
        hold_number(&mut host, Decimal::from(value))
    })?;

    linker.func_wrap(MODULE, "decimal_round", |host: Host<'_>, value: Ref| {
        let strategy = rust_decimal::RoundingStrategy::MidpointAwayFromZero;
        let rounded = number(&host, value)?.round_dp_with_strategy(0, strategy);

        rounded.to_i64().ok_or_else(|| Stop::because(Why::TooLarge))
    })?;

    linker.func_wrap(MODULE, "text_int", |mut host: Host<'_>, text: Ref| {
        let text = read(&mut host, text)?;
        let found = Some(&*text.of).filter(|text| is_number(text, false));

        option(&mut host, found.and_then(|text| text.parse().ok()).map(Value::Int))
    })?;

    linker.func_wrap(MODULE, "text_decimal", |mut host: Host<'_>, text: Ref| {
        let text = read(&mut host, text)?;
        let found = Some(&*text.of).filter(|text| is_number(text, true));

        let value = match found.and_then(decimal::parse) {
            Some(value) => Some(node(&mut host, value)?),
            None => None,
        };

        option(&mut host, value)
    })?;

    Ok(())
}

/// Whether a text is a number as Keela writes it, with a sign and perhaps a fraction.
fn is_number(text: &str, fraction: bool) -> bool {
    let is_whole = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let digits = text.strip_prefix('-').unwrap_or(text);

    match digits.split_once('.') {
        Some((whole, part)) => fraction && is_whole(whole) && is_whole(part),
        None => is_whole(digits),
    }
}

fn number(host: &Host<'_>, value: Ref) -> Outcome<Decimal> {
    decimal_in(&take(host, value)?)
}

pub(crate) fn decimal_in(value: &Value) -> Outcome<Decimal> {
    match value {
        Value::Decimal(value) => Ok(value.of),
        _ => Err(wrong("a Decimal was expected")),
    }
}

fn node(host: &mut Host<'_>, value: Decimal) -> Outcome<Value> {
    let charge = reserve(host, size_of::<Node<Decimal>>())?;

    Ok(Value::Decimal(Node::new(value, 0, charge)))
}

pub(crate) fn hold_number(host: &mut Host<'_>, value: Decimal) -> Outcome<Ref> {
    let value = node(host, value)?;

    hold(host, value)
}
