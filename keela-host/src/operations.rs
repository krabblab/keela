//! What a program can ask of the runtime: to make values, to look into them, and to print.
//!
//! None of these reaches outside, except for `print` and what `files` holds. Working out
//! declarations goes through the same ones. The checker makes sure that no declaration uses those,
//! and a program that only works them out has no permissions.

use std::io::ErrorKind;
use std::sync::PoisonError;

use wasmtime::Linker;

use crate::image::{Image, Shape};
use crate::setups::Teller;

use crate::state::{
    Host, Outcome, Ref, State, failed, hold, list, parts, record, reserve, spend, steps_left, take,
    text, text_in, wrap, wrong,
};

use crate::stop::{Stop, Why};
use crate::value::{LOOK_STEPS, Value};

/// The name that everything here has as a module.
pub(crate) const MODULE: &str = "keela";

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    scalars(linker)?;
    holders(linker)?;
    records(linker)?;
    outside(linker)?;

    crate::files::add_to(linker)?;
    crate::commands::add_to(linker)?;
    crate::requests::add_to(linker)?;
    crate::numbers::add_to(linker)?;
    crate::texts::add_to(linker)?;
    crate::collections::add_to(linker)?;
    crate::setups::add_to(linker)?;
    crate::rounds::add_to(linker)
}

/// Values that WebAssembly has types of its own for, when something else holds them.
fn scalars(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "literal", |mut host: Host<'_>, index: u32| {
        let literal = host.data().shared.literals.get(index as usize).cloned();

        hold(&mut host, literal.ok_or_else(|| wrong("a literal is missing"))?)
    })?;

    linker.func_wrap(MODULE, "int", |mut host: Host<'_>, value: i64| {
        hold(&mut host, Value::Int(value))
    })?;

    linker.func_wrap(MODULE, "bool", |mut host: Host<'_>, value: u32| {
        hold(&mut host, Value::Bool(value != 0))
    })?;

    linker.func_wrap(MODULE, "choice", |mut host: Host<'_>, value: u32, of: u32| {
        hold(&mut host, Value::Choice { of, value })
    })?;

    linker.func_wrap(MODULE, "function", |mut host: Host<'_>, index: u32| {
        hold(&mut host, Value::Function(index))
    })?;

    linker.func_wrap(MODULE, "push", |mut host: Host<'_>, value: Ref| {
        let value = take(&host, value)?;

        host.data_mut().parts.push(value);

        Ok(())
    })?;

    linker.func_wrap(MODULE, "push_int", |mut host: Host<'_>, value: i64| {
        host.data_mut().parts.push(Value::Int(value));
    })?;

    linker.func_wrap(MODULE, "push_bool", |mut host: Host<'_>, value: u32| {
        host.data_mut().parts.push(Value::Bool(value != 0));
    })?;

    linker.func_wrap(MODULE, "push_choice", |mut host: Host<'_>, value: u32, of: u32| {
        host.data_mut().parts.push(Value::Choice { of, value });
    })?;

    linker.func_wrap(MODULE, "as_int", |host: Host<'_>, value: Ref| int(&take(&host, value)?))?;

    linker.func_wrap(MODULE, "as_word", |host: Host<'_>, value: Ref| word(&take(&host, value)?))?;

    Ok(())
}

/// Options, results, and errors.
fn holders(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "some", |mut host: Host<'_>, value: Ref| {
        let value = take(&host, value)?;
        let value = Value::Some(wrap(&mut host, value)?);

        hold(&mut host, value)
    })?;

    linker.func_wrap(MODULE, "ok", |mut host: Host<'_>, value: Ref| {
        let value = take(&host, value)?;
        let value = Value::Ok(wrap(&mut host, value)?);

        hold(&mut host, value)
    })?;

    linker.func_wrap(MODULE, "failed", |mut host: Host<'_>, message: Ref, place: Ref| {
        let (message, place) = (text_in(&host, message)?, text_in(&host, place)?);
        let value = failed(&mut host, message, place)?;

        hold(&mut host, value)
    })?;

    // Whether there is a value in an option or a result.
    linker.func_wrap(MODULE, "holds", |host: Host<'_>, value: Ref| match take(&host, value)? {
        Value::Some(_) | Value::Ok(_) => Ok(1),
        Value::None | Value::Failed(_) => Ok(0),
        _ => Err(wrong("an Option or a Result was expected")),
    })?;

    linker.func_wrap(MODULE, "inside", |mut host: Host<'_>, value: Ref| {
        let inside = inside(&host, value)?;

        hold(&mut host, inside)
    })?;

    linker.func_wrap(MODULE, "inside_int", |host: Host<'_>, value: Ref| {
        int(&inside(&host, value)?)
    })?;

    linker.func_wrap(MODULE, "inside_word", |host: Host<'_>, value: Ref| {
        word(&inside(&host, value)?)
    })?;

    linker.func_wrap(MODULE, "equal", |mut host: Host<'_>, a: Ref, b: Ref| {
        let (a, b) = (take(&host, a)?, take(&host, b)?);

        equal(&mut host, &a, &b).map(u32::from)
    })?;

    linker.func_wrap(MODULE, "fit", |mut host: Host<'_>, value: Ref, shape: u32, place: Ref| {
        let value = take(&host, value)?;
        let place = text_in(&host, place)?;
        let shared = host.data().shared.clone();
        let image = &shared.image;
        let shape = image.shapes.get(shape as usize).ok_or_else(|| wrong("a type is missing"))?;
        let mut left = steps_left(&host)?;
        let before = left;

        let fits = is_of(&value, shape, &mut left).ok_or(wasmtime::Trap::OutOfFuel)?;

        spend(&mut host, usize::try_from(before - left).unwrap_or(usize::MAX))?;

        let result = if fits {
            Value::Ok(wrap(&mut host, value)?)
        } else {
            let message = format!(
                "this is {}, and {} was expected",
                described(&value, image),
                with_article(&name_of(shape, image))
            );

            let message = text(&mut host, message)?;

            failed(&mut host, message, place)?
        };

        hold(&mut host, result)
    })?;

    Ok(())
}

pub(crate) fn equal(host: &mut Host<'_>, a: &Value, b: &Value) -> Outcome<bool> {
    let before = steps_left(host)?;
    let mut left = before;
    let equal = a.is_equal(b, &mut left).ok_or(wasmtime::Trap::OutOfFuel)?;

    spend(host, usize::try_from(before - left).unwrap_or(usize::MAX))?;

    Ok(equal)
}

/// An Int without anything around it.
pub(crate) fn int(value: &Value) -> Outcome<i64> {
    match value {
        Value::Int(value) => Ok(*value),
        _ => Err(wrong("an Int was expected")),
    }
}

/// What WebAssembly holds in 32 bits.
pub(crate) fn word(value: &Value) -> Outcome<u32> {
    match value {
        Value::Bool(value) => Ok(u32::from(*value)),
        Value::Choice { value, .. } => Ok(*value),
        Value::Function(index) => Ok(*index),
        _ => Err(wrong("a Bool, an enum, or a function was expected")),
    }
}

fn inside(host: &Host<'_>, held: Ref) -> Outcome<Value> {
    match take(host, held)? {
        Value::Some(inner) | Value::Ok(inner) => Ok(inner.of.clone()),
        Value::Failed(failure) => Ok(Value::Error(failure)),
        _ => Err(wrong("nothing is inside")),
    }
}

fn records(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "record", |mut host: Host<'_>, of: u32, order: u32, count: u32| {
        let values = parts(&mut host, count)?;
        let shared = host.data().shared.clone();
        let order = shared.image.orders.get(order as usize).ok_or_else(|| wrong("no order"))?;
        let mut fields = vec![Value::Nothing; values.len()];

        for (index, value) in order.iter().zip(values) {
            *fields.get_mut(*index as usize).ok_or_else(|| wrong("no such field"))? = value;
        }

        let record = record(&mut host, of, fields)?;

        hold(&mut host, record)
    })?;

    // A copy with other values for some fields.
    linker.func_wrap(
        MODULE,
        "with",
        |mut host: Host<'_>, whole: Ref, order: u32, count: u32| {
            let values = parts(&mut host, count)?;
            let shared = host.data().shared.clone();
            let order = shared.image.orders.get(order as usize).ok_or_else(|| wrong("no order"))?;

            let Value::Record(whole) = take(&host, whole)? else {
                return Err(wrong("a record was expected"));
            };

            let mut fields = whole.of.fields.clone();

            for (index, value) in order.iter().zip(values) {
                *fields.get_mut(*index as usize).ok_or_else(|| wrong("no such field"))? = value;
            }

            let record = record(&mut host, whole.of.of, fields)?;

            hold(&mut host, record)
        },
    )?;

    linker.func_wrap(MODULE, "field", |mut host: Host<'_>, whole: Ref, index: u32| {
        let field = field(&host, whole, index)?;

        hold(&mut host, field)
    })?;

    linker.func_wrap(MODULE, "field_int", |host: Host<'_>, whole: Ref, index: u32| {
        int(&field(&host, whole, index)?)
    })?;

    linker.func_wrap(MODULE, "field_word", |host: Host<'_>, whole: Ref, index: u32| {
        word(&field(&host, whole, index)?)
    })?;

    Ok(())
}

fn field(host: &Host<'_>, whole: Ref, index: u32) -> Outcome<Value> {
    let field = match (take(host, whole)?, index) {
        (Value::Record(whole), _) => whole.of.fields.get(index as usize).cloned(),
        (Value::Error(failure), 0) => Some(Value::Text(failure.of.message.clone())),
        (Value::Error(failure), 1) => Some(Value::Text(failure.of.place.clone())),
        _ => None,
    };

    field.ok_or_else(|| wrong("no such field"))
}

/// What ends a program or can be seen outside of it.
fn outside(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "print", |mut host: Host<'_>, value: Ref| {
        let mut line = String::new();

        if !take(&host, value)?.show(&host.data().shared.image, &mut line) {
            return Err(wrong("this cannot be shown"));
        }

        line.push('\n');
        spend(&mut host, line.len() / 8)?;

        let mut output = host.data().shared.output.lock().unwrap_or_else(PoisonError::into_inner);

        output.write_all(line.as_bytes()).map_err(|error| {
            Stop::because(match error.kind() {
                ErrorKind::BrokenPipe => Why::Unread,
                _ => Why::Output(error.to_string()),
            })
        })
    })?;

    linker.func_wrap(
        MODULE,
        "ask",
        |mut host: Host<'_>, agent: Ref, _prompt: Ref, place: Ref| {
            let place = text_in(&host, place)?;
            let agent = take(&host, agent)?;

            let shared = host.data().shared.clone();

            let why = match Teller::new(&shared.image).told(&agent) {
                Some(keela_target::Value::Block(agent)) => shared
                    .agents
                    .may_ask(&agent, &shared.image.permissions)
                    .err()
                    .unwrap_or_else(|| "this version of Keela cannot ask agents yet".to_owned()),

                _ => "this agent is too large to be asked".to_owned(),
            };

            let message = text(&mut host, &why)?;
            let answer = failed(&mut host, message, place)?;

            hold(&mut host, answer)
        },
    )?;

    // Ends the program when a result of `main` is a failure.
    linker.func_wrap(MODULE, "finish", |host: Host<'_>, value: Ref| match take(&host, value)? {
        Value::Failed(failure) | Value::Error(failure) => Err(Stop::because(Why::Failed {
            message: failure.of.message.of.to_string(),
            place: failure.of.place.of.to_string(),
        })),

        _ => Ok(()),
    })?;

    linker.func_wrap(MODULE, "constant", |mut host: Host<'_>, index: u32| {
        let shared = host.data().shared.clone();

        match shared.constants.get(index as usize).and_then(std::sync::OnceLock::get) {
            Some(value) => hold(&mut host, value.clone()),
            None => Ok(None),
        }
    })?;

    linker.func_wrap(MODULE, "keep_constant", |host: Host<'_>, index: u32, value: Ref| {
        let value = take(&host, value)?;

        // Another thread may have been faster, with the same value.
        if let Some(constant) = host.data().shared.constants.get(index as usize) {
            let _ = constant.set(value);
        }

        Ok(())
    })?;

    Ok(())
}

pub(crate) fn items(host: &mut Host<'_>, held: Ref) -> Outcome<Vec<Value>> {
    match take(host, held)? {
        Value::List(list) => {
            spend(host, list.of.length)?;

            Ok(list.of.items())
        }

        _ => Err(wrong("a list was expected")),
    }
}

/// Holds a list of texts, whose memory together with that of the texts is known before.
pub(crate) fn hold_texts<'t>(
    host: &mut Host<'_>,
    parts: impl Iterator<Item = &'t str>,
) -> Outcome<Ref> {
    let mut texts = Vec::new();

    for part in parts {
        texts.push(Value::Text(text(host, part)?));

        // The room for the list itself is taken only at its end, so it is asked for on the way.
        if texts.len().is_power_of_two() {
            drop(reserve(host, 2 * texts.len() * size_of::<Value>())?);
        }
    }

    let texts = list(host, texts)?;

    hold(host, texts)
}

/// Whether a value is of a type. There is no answer when no steps are left.
fn is_of(value: &Value, shape: &Shape, steps: &mut u64) -> Option<bool> {
    *steps = steps.checked_sub(LOOK_STEPS)?;

    Some(match (shape, value) {
        (Shape::Any, _)
        | (Shape::Bool, Value::Bool(_))
        | (Shape::Int, Value::Int(_))
        | (Shape::Decimal, Value::Decimal(_))
        | (Shape::Text, Value::Text(_))
        | (Shape::Option(_), Value::None) => true,

        (Shape::Record(wanted), Value::Record(record)) => record.of.of == *wanted,
        (Shape::Enum(wanted), Value::Choice { of, .. }) => of == wanted,
        (Shape::Option(inner), Value::Some(value)) => return is_of(&value.of, inner, steps),

        (Shape::List(inner), Value::List(list)) => {
            for item in list.of.each() {
                if !is_of(&item, inner, steps)? {
                    return Some(false);
                }
            }

            true
        }

        (Shape::Map(inner), Value::Map(map)) => {
            for (_, value) in map.of.entries() {
                if !is_of(value, inner, steps)? {
                    return Some(false);
                }
            }

            true
        }

        _ => false,
    })
}

fn name_of(shape: &Shape, image: &Image) -> String {
    let named = |names: &[crate::image::Named], index: u32| {
        names.get(index as usize).map_or(String::new(), |named| named.name.clone())
    };

    match shape {
        Shape::Any => "Any".to_owned(),
        Shape::Bool => "Bool".to_owned(),
        Shape::Int => "Int".to_owned(),
        Shape::Decimal => "Decimal".to_owned(),
        Shape::Text => "String".to_owned(),
        Shape::List(inner) => format!("List<{}>", name_of(inner, image)),
        Shape::Map(inner) => format!("Map<String, {}>", name_of(inner, image)),
        Shape::Option(inner) => format!("Option<{}>", name_of(inner, image)),
        Shape::Record(index) => named(&image.records, *index),
        Shape::Enum(index) => named(&image.enums, *index),
    }
}

fn described(value: &Value, image: &Image) -> String {
    let name = match value {
        Value::Bool(_) => "Bool",
        Value::Int(_) => "Int",
        Value::Decimal(_) => "Decimal",
        Value::Amount(amount) => return amount.of.described().to_owned(),
        Value::Text(_) => "String",
        Value::List(_) => "List",
        Value::Map(_) => "Map",
        Value::None => return "missing".to_owned(),
        Value::Some(_) => "Option",

        Value::Record(record) => {
            return with_article(&name_of(&Shape::Record(record.of.of), image));
        }

        Value::Choice { of, .. } => return with_article(&name_of(&Shape::Enum(*of), image)),
        Value::Error(_) => "Error",
        Value::Block(block) => return format!("the {} {}", block.of.kind.of, block.of.name.of),
        Value::Secret(_) => "Secret",
        Value::Nothing | Value::Function(_) | Value::Ok(_) | Value::Failed(_) => "function",
    };

    with_article(name)
}

fn with_article(name: &str) -> String {
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };

    format!("{article} {name}")
}
