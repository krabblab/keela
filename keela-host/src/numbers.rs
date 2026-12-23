//! Calculating with Decimals.
//!
//! They have up to 28 digits and are exact, so `0.1 + 0.2` is `0.3`. An Int is calculated by the
//! processor, and only turned into other values here.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use wasmtime::Linker;

use crate::operations::MODULE;
use crate::state::{Host, Outcome, Ref, State, hold, option, reserve, take, text_in, wrong};
use crate::stop::{Stop, Why};
use crate::value::{Node, Value};

type Calculation = fn(Decimal, Decimal) -> Option<Decimal>;

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    let calculations: [(&str, Calculation); 5] = [
        ("add", Decimal::checked_add),
        ("subtract", Decimal::checked_sub),
        ("multiply", Decimal::checked_mul),
        ("divide", Decimal::checked_div),
        ("remainder", Decimal::checked_rem),
    ];

    for (name, calculate) in calculations {
        let divides = matches!(name, "divide" | "remainder");

        linker.func_wrap(MODULE, name, move |mut host: Host<'_>, a: Ref, b: Ref| {
            let (a, b) = (number(&host, a)?, number(&host, b)?);

            if divides && b.is_zero() {
                return Err(Stop::because(Why::DividedByZero));
            }

            let result = calculate(a, b).ok_or_else(|| Stop::because(Why::TooLarge))?;

            hold_number(&mut host, result)
        })?;
    }

    linker.func_wrap(MODULE, "negate", |mut host: Host<'_>, value: Ref| {
        let value = number(&host, value)?;

        hold_number(&mut host, -value)
    })?;

    // Less than zero, zero, or more, as the first is to the second.
    linker.func_wrap(MODULE, "compare", |host: Host<'_>, a: Ref, b: Ref| {
        Ok(number(&host, a)?.cmp(&number(&host, b)?) as i32)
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
        let text = text_in(&host, text)?;
        let found = Some(&*text.of).filter(|text| is_number(text, false));

        option(&mut host, found.and_then(|text| text.parse().ok()).map(Value::Int))
    })?;

    linker.func_wrap(MODULE, "text_decimal", |mut host: Host<'_>, text: Ref| {
        let text = text_in(&host, text)?;
        let found = Some(&*text.of).filter(|text| is_number(text, true));

        let value = match found.and_then(|text| Decimal::from_str_exact(text).ok()) {
            Some(value) => Some(decimal(&mut host, value)?),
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
    match take(host, value)? {
        Value::Decimal(value) => Ok(value.of),
        _ => Err(wrong("a Decimal was expected")),
    }
}

fn decimal(host: &mut Host<'_>, value: Decimal) -> Outcome<Value> {
    let charge = reserve(host, size_of::<Node<Decimal>>())?;

    Ok(Value::Decimal(Node::new(value, 0, charge)))
}

fn hold_number(host: &mut Host<'_>, value: Decimal) -> Outcome<Ref> {
    let value = decimal(host, value)?;

    hold(host, value)
}
