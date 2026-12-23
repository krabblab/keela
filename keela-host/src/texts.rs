//! What a String can do.

use wasmtime::Linker;

use crate::operations::{MODULE, hold_texts};
use crate::state::{Host, Outcome, Ref, State, hold, parts, reserve, spend, text, text_in, wrong};
use crate::value::Value;

type Test = fn(&str, &str) -> bool;
type Change = fn(&str) -> String;

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "text", |mut host: Host<'_>, count: u32| {
        let parts = parts(&mut host, count)?;

        if parts.iter().any(|part| matches!(part, Value::Secret(_))) {
            let secret = crate::setups::join(&mut host, &parts)?;

            return hold(&mut host, secret);
        }

        let length = parts.iter().map(Value::shown_length).sum();
        let mut whole = String::new();

        make_room(&mut host, length)?;

        for part in &parts {
            if !part.show(&host.data().shared.image, &mut whole) {
                return Err(wrong("this cannot be shown"));
            }
        }

        hold_text(&mut host, whole)
    })?;

    linker.func_wrap(MODULE, "text_length", |mut host: Host<'_>, whole: Ref| {
        let whole = read(&mut host, whole)?;

        Ok(whole.of.chars().count() as i64)
    })?;

    let tests: [(&str, Test); 3] = [
        ("text_contains", |whole, part| whole.contains(part)),
        ("text_starts_with", |whole, part| whole.starts_with(part)),
        ("text_ends_with", |whole, part| whole.ends_with(part)),
    ];

    for (name, test) in tests {
        linker.func_wrap(MODULE, name, move |mut host: Host<'_>, whole: Ref, part: Ref| {
            let (whole, part) = (read(&mut host, whole)?, read(&mut host, part)?);

            Ok(u32::from(test(&whole.of, &part.of)))
        })?;
    }

    linker.func_wrap(MODULE, "text_split", |mut host: Host<'_>, whole: Ref, mark: Ref| {
        let (whole, mark) = (read(&mut host, whole)?, read(&mut host, mark)?);

        if mark.of.is_empty() {
            let characters = whole.of.char_indices();
            let characters = characters.map(|(at, c)| &whole.of[at..at + c.len_utf8()]);

            return hold_texts(&mut host, characters);
        }

        hold_texts(&mut host, whole.of.split(&*mark.of))
    })?;

    linker.func_wrap(MODULE, "text_lines", |mut host: Host<'_>, whole: Ref| {
        let whole = read(&mut host, whole)?;

        hold_texts(&mut host, whole.of.lines())
    })?;

    linker.func_wrap(MODULE, "text_trim", |mut host: Host<'_>, whole: Ref| {
        let whole = read(&mut host, whole)?;

        make_room(&mut host, whole.of.len())?;
        hold_text(&mut host, whole.of.trim())
    })?;

    let changes: [(&str, Change); 2] =
        [("text_lower", str::to_lowercase), ("text_upper", str::to_uppercase)];

    for (name, change) in changes {
        linker.func_wrap(MODULE, name, move |mut host: Host<'_>, whole: Ref| {
            let whole = read(&mut host, whole)?;

            // A letter can become up to three.
            make_room(&mut host, 3 * whole.of.len())?;
            hold_text(&mut host, change(&whole.of))
        })?;
    }

    linker.func_wrap(
        MODULE,
        "text_replace",
        |mut host: Host<'_>, whole: Ref, old: Ref, new: Ref| {
            let (whole, old) = (read(&mut host, whole)?, read(&mut host, old)?);
            let new = text_in(&host, new)?;

            if old.of.is_empty() {
                return hold(&mut host, Value::Text(whole));
            }

            let count = whole.of.matches(&*old.of).count();
            let length = count.saturating_mul(new.of.len()).saturating_add(whole.of.len());

            make_room(&mut host, length)?;
            hold_text(&mut host, whole.of.replace(&*old.of, &new.of))
        },
    )?;

    Ok(())
}

/// Takes a text that is about to be read from its start to its end.
pub(crate) fn read(host: &mut Host<'_>, held: Ref) -> Outcome<crate::value::Text> {
    let text = text_in(host, held)?;

    spend(host, text.of.len() / 8)?;

    Ok(text)
}

/// Makes sure that a text of this length has room, before anything makes it.
pub(crate) fn make_room(host: &mut Host<'_>, length: usize) -> Outcome<()> {
    spend(host, length / 8)?;

    reserve(host, length).map(drop)
}

pub(crate) fn hold_text(host: &mut Host<'_>, made: impl Into<Box<str>>) -> Outcome<Ref> {
    let made = Value::Text(text(host, made)?);

    hold(host, made)
}
