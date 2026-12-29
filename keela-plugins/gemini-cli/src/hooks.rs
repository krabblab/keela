//! Hooks, in the settings.
//!
//! See <https://geminicli.com/docs/hooks/reference>.

use keela_target::options;
use keela_target::values::{block, entries, field, get, list, option, part, text};
use keela_target::{Block, Refused, Scope, Value};

use crate::describe::NAME;
use crate::options::{GROUP, HOOK};
use crate::tools;

/// The events of Keela, and what they are called there.
const EVENTS: [(&str, &str); 6] = [
    ("start", "SessionStart"),
    ("prompt", "BeforeAgent"),
    ("before_tool", "BeforeTool"),
    ("after_tool", "AfterTool"),
    ("finish", "AfterAgent"),
    ("end", "SessionEnd"),
];

const MATCHER: &str = GROUP[0].name;

/// The event of a hook, and its group with the one command.
pub fn write(hook: &Block) -> Result<(String, Value), Refused> {
    let Block { name, .. } = hook;
    let word = hook.field("on").and_then(|field| field.value.as_text()).unwrap_or_default();

    let (_, event) = EVENTS.iter().find(|(known, _)| *known == word).ok_or_else(|| {
        Refused::field("on", format!("the hook `{name}` waits for `{word}`, which nothing here is"))
    })?;

    if option(hook, NAME, MATCHER).is_some() && matches!(word, "prompt" | "finish") {
        return Err(Refused::field(
            "gemini_cli.matcher",
            format!(
                "the hook `{name}` has a `{MATCHER}`, and Gemini CLI runs it on every `{word}` anyway. Take it out"
            ),
        ));
    }

    let mut handler = vec![
        ("type".to_owned(), text("command")),
        (
            "command".to_owned(),
            hook.field("run").map_or_else(|| text(""), |field| field.value.clone()),
        ),
    ];

    if let Some(Value::Duration(seconds)) = hook.field("timeout").map(|field| &field.value) {
        let milliseconds = milliseconds(seconds).ok_or_else(|| {
            Refused::field("timeout", format!(
                "the hook `{name}` has a `timeout` of {seconds} seconds, and Gemini CLI counts from 1 millisecond. \
                 Give it another one"
            ))
        })?;

        handler.push(("timeout".to_owned(), Value::Int(milliseconds)));
    }

    let single = |options: &[_]| {
        let all = options::write(options, hook)?.into_iter();

        Ok::<_, Refused>(all.map(|(key, value)| (key.join("."), value)).collect::<Vec<_>>())
    };

    handler.extend(single(&HOOK)?);

    let mut group = Vec::new();

    if let Some(matcher) = matcher(hook) {
        group.push((MATCHER.to_owned(), text(matcher)));
    }

    group.extend(single(&GROUP)?);
    group.push(("hooks".to_owned(), Value::List(vec![Value::Map(handler)])));

    Ok(((*event).to_owned(), Value::Map(group)))
}

/// Whole milliseconds, and at least one. Gemini CLI takes 0 for no answer to the question how long.
fn milliseconds(seconds: &str) -> Option<i64> {
    let (whole, part) = seconds.split_once('.').unwrap_or((seconds, ""));

    // What is smaller than a millisecond is rounded up, so that nothing ends too early.
    let digits: String = part.chars().chain("000".chars()).take(3).collect();
    let more = i64::from(part.chars().skip(3).any(|digit| digit != '0'));

    let whole: i64 = whole.parse().ok()?;
    let found = whole.checked_mul(1000)?.checked_add(digits.parse().ok()?)?.checked_add(more)?;

    (!seconds.starts_with('-') && found > 0).then_some(found)
}

fn seconds(milliseconds: i64) -> String {
    let text = format!("{}.{:03}", milliseconds / 1000, milliseconds % 1000);

    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What a hook runs for. Nothing comes back for one that always runs.
///
/// A pattern is looked for anywhere in the name of a tool, so the names need a beginning and an end.
fn matcher(hook: &Block) -> Option<String> {
    let names = tools::names(hook.words("tools"));
    let more = option(hook, NAME, MATCHER).and_then(Value::as_text);
    let only = format!("^({})$", names.join("|"));

    match more {
        None if names.is_empty() => None,
        None => Some(only),
        Some(more) if names.is_empty() => Some(more.to_owned()),
        Some(more) => Some(format!("{only}|{more}")),
    }
}

/// Reads all hooks. What no block can say goes to `left`, with its place and the reason.
pub fn read(scope: Scope, hooks: &Value, left: &mut Vec<(String, String)>) -> Vec<Block> {
    let mut found = Vec::new();

    if !matches!(hooks, Value::Map(_)) {
        left.push(("all of them".to_owned(), "they have no names of events".to_owned()));
    }

    for (event, groups) in entries(hooks) {
        let Some((word, _)) = EVENTS.iter().find(|(_, known)| known == event) else {
            left.push((event.clone(), "a setup has no event like this".to_owned()));
            continue;
        };

        let Value::List(groups) = groups else {
            left.push((event.clone(), "it is no list".to_owned()));
            continue;
        };

        let mut count = 0;

        for (index, group) in groups.iter().enumerate() {
            let what = format!("{event}, group {}", index + 1);

            let handlers = match read_group(group) {
                Ok(handlers) => handlers,

                Err(why) => {
                    left.push((what, why));
                    continue;
                }
            };

            for handler in handlers {
                count += 1;

                match read_one(scope, &format!("{word}_{count}"), word, group, handler) {
                    Ok(hook) => found.push(hook),
                    Err(why) => left.push((format!("{event}, number {count}"), why)),
                }
            }
        }
    }

    found
}

/// The hooks of a group. One with anything else could run for less than what is read here, so none of it is taken
/// then.
fn read_group(group: &Value) -> Result<&[Value], String> {
    let is_known = |key: &str| matches!(key, "matcher" | "sequential" | "hooks");

    if let Some((key, _)) = entries(group).iter().find(|(key, _)| !is_known(key)) {
        return Err(format!("it has `{key}`, which a setup has nothing for"));
    }

    match get(group, "hooks") {
        Some(Value::List(handlers)) => Ok(handlers),
        _ => Err("it has no list of `hooks`".to_owned()),
    }
}

fn read_one(
    scope: Scope,
    name: &str,
    word: &str,
    group: &Value,
    handler: &Value,
) -> Result<Block, String> {
    let command = get(handler, "command").and_then(Value::as_text);

    let Some(command) =
        command.filter(|_| get(handler, "type").and_then(Value::as_text) == Some("command"))
    else {
        return Err("a setup only has hooks that run a command".to_owned());
    };

    let is_known = |key: &str| {
        matches!(key, "type" | "command" | "timeout") || HOOK.iter().any(|own| own.key == key)
    };

    // Without one of these, it would run in another way.
    if let Some((key, _)) = entries(handler).iter().find(|(key, _)| !is_known(key)) {
        return Err(format!("it has `{key}`, which a setup has nothing for"));
    }

    let mut fields = vec![field("on", text(word)), field("run", text(command))];
    let mut own = Vec::new();

    let matcher = match get(group, "matcher") {
        Some(matcher) => matcher.as_text().ok_or("its `matcher` is no text")?.trim(),
        None => "",
    };

    // On the others, it says nothing.
    if !matches!(matcher, "" | "*") && !matches!(word, "prompt" | "finish") {
        match only_words(word, matcher) {
            Some(words) => fields.push(field("tools", list(words))),
            None => own.push(field(MATCHER, text(matcher))),
        }
    }

    match get(handler, "timeout") {
        Some(Value::Int(time @ 1..)) => {
            fields.push(field("timeout", Value::Duration(seconds(*time))));
        }

        Some(_) => return Err("its `timeout` is no whole number of milliseconds".to_owned()),

        None => {}
    }

    let mut odd = Vec::new();

    own.extend(options::read(scope, &GROUP, group, &mut odd));
    own.extend(options::read(scope, &HOOK, handler, &mut odd));

    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what Gemini CLI takes there"));
    }

    fields.extend(part(NAME, own));

    Ok(block("hook", name, fields))
}

/// The words for a pattern that names exactly their tools, as a setup writes it.
fn only_words(word: &str, matcher: &str) -> Option<Vec<String>> {
    let names = matcher.strip_prefix("^(")?.strip_suffix(")$")?;

    let is_name =
        |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');

    let names: Vec<_> = names.split('|').map(str::to_owned).collect();
    let (words, rest) = tools::words(&names);

    let is_all =
        word.ends_with("_tool") && rest.is_empty() && names.iter().all(|name| is_name(name));

    is_all.then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_the_same_when_it_is_read_again() {
        for (written, wanted, again) in [
            ("5", Some(5000), "5"),
            ("0.25", Some(250), "0.25"),
            ("1.0001", Some(1001), "1.001"),
            ("90.5", Some(90_500), "90.5"),
            ("0", None, ""),
            ("0.0", None, ""),
            ("-1", None, ""),
            ("-0.5", None, ""),
            ("99999999999999999999", None, ""),
        ] {
            assert_eq!(milliseconds(written), wanted, "{written}");

            if let Some(wanted) = wanted {
                assert_eq!(seconds(wanted), again);
            }
        }
    }

    #[test]
    fn a_pattern_becomes_words_only_when_it_names_all_of_their_tools() {
        assert_eq!(only_words("before_tool", "^(grep_search|glob)$").unwrap(), ["search"]);

        for (word, matcher) in [
            ("before_tool", "grep_search|glob"),
            ("before_tool", "^(glob)$"),
            ("before_tool", "^(grep_search|glob)$|mcp_.*"),
            ("start", "^(run_shell_command)$"),
        ] {
            assert_eq!(only_words(word, matcher), None, "{matcher}");
        }
    }
}
