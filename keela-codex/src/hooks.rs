//! Hooks, in the configuration, in a profile, or in a file of their own.
//!
//! See <https://learn.chatgpt.com/docs/hooks>.

use keela_target::values::{block, entries, field, get, list, option, part, text};
use keela_target::{Block, Refused, Scope, Value};

use crate::describe::NAME;
use crate::options::{self, HOOK};

/// The tools that a hook can wait for, by the words of Keela, with the name that Codex has first and others
/// that mean the same. It reads and searches with commands, and hooks never see how it searches the web. See
/// <https://learn.chatgpt.com/docs/hooks#tool-coverage>.
pub const TOOLS: [(&str, &[&str]); 2] =
    [("edit", &["apply_patch", "Edit", "Write"]), ("run", &["Bash"])];

/// The events of Keela, and what they are called there.
const EVENTS: [(&str, &str); 6] = [
    ("start", "SessionStart"),
    ("prompt", "UserPromptSubmit"),
    ("before_tool", "PreToolUse"),
    ("after_tool", "PostToolUse"),
    ("finish", "Stop"),
    ("end", "SessionEnd"),
];

/// Codex never looks at the matcher of these.
const WITHOUT_MATCHER: [&str; 2] = ["prompt", "finish"];

/// How many seconds a hook has when a session ends.
const LONGEST_END: i64 = 3;

/// The event of a hook, and its group with the one command.
pub fn write(hook: &Block) -> Result<(String, Value), Refused> {
    let Block { name, .. } = hook;
    let word = hook.field("on").and_then(|field| field.value.as_text()).unwrap_or_default();

    let (_, event) = EVENTS.iter().find(|(known, _)| *known == word).ok_or_else(|| {
        Refused::field("on", format!("the hook `{name}` waits for `{word}`, which nothing here is"))
    })?;

    if option(hook, NAME, "matcher").is_some() && WITHOUT_MATCHER.contains(&word) {
        return Err(Refused::field(
            "codex.matcher",
            format!(
                "the hook `{name}` has a `matcher`, and Codex does not look at it on `{word}`. Take it out"
            ),
        ));
    }

    if word == "end" && option(hook, NAME, "async") == Some(&Value::Bool(true)) {
        return Err(Refused::field(
            "codex.async",
            format!(
                "the hook `{name}` is `async`, and Codex always waits for one on `end`. Take it out"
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
        let seconds: i64 = seconds.parse().map_err(|_| {
            Refused::field("timeout", format!("the hook `{name}` has a `timeout` of {seconds} seconds, and Codex only takes whole ones"))
        })?;

        // Codex reads its whole configuration, or none of it, and no number there is below zero.
        if seconds < 0 {
            return Err(Refused::field(
                "timeout",
                format!(
                    "the hook `{name}` has a `timeout` of {seconds} seconds, and with less than 0 Codex cannot read its \
                     configuration. Give it another one"
                ),
            ));
        }

        if word == "end" && seconds > LONGEST_END {
            return Err(Refused::field(
                "timeout",
                format!(
                    "the hook `{name}` has a `timeout` of {seconds} seconds, and on `end` Codex waits {LONGEST_END} at \
                     the most"
                ),
            ));
        }

        handler.push(("timeout".to_owned(), Value::Int(seconds)));
    }

    let own = options::write(&HOOK, hook)?;

    handler.extend(own.into_iter().map(|(key, value)| (key.join("."), value)));

    let mut group = Vec::new();

    if let Some(matcher) = matcher(hook) {
        group.push(("matcher".to_owned(), text(matcher)));
    }

    group.push(("hooks".to_owned(), Value::List(vec![Value::Map(handler)])));

    Ok(((*event).to_owned(), Value::Map(group)))
}

/// What a hook runs for. Nothing comes back for one that always runs.
fn matcher(hook: &Block) -> Option<String> {
    let of = |word: &str| TOOLS.iter().find(|(known, _)| *known == word).map(|(_, names)| names[0]);
    let names: Vec<_> = hook.words("tools").filter_map(of).collect();
    let more = option(hook, NAME, "matcher").and_then(Value::as_text);

    match more {
        None if names.is_empty() => None,
        None => Some(names.join("|")),
        Some(more) if names.is_empty() => Some(more.to_owned()),
        Some(more) if is_plain(more) => Some(format!("{}|{more}", names.join("|"))),
        // A pattern is looked for anywhere in a name, so the names need an end.
        Some(more) => Some(format!("^({})$|{more}", names.join("|"))),
    }
}

/// Whether Codex takes a matcher for a list of names and no pattern, as its source has it:
/// <https://github.com/openai/codex/blob/main/codex-rs/hooks/src/engine/matcher.rs>.
fn is_plain(matcher: &str) -> bool {
    matcher.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '|')
}

/// Reads all hooks that a file has. What no block can say goes to `left`, with its place and the reason.
pub fn read(scope: Scope, hooks: &Value, left: &mut Vec<(String, String)>) -> Vec<Block> {
    let mut found = Vec::new();

    if !matches!(hooks, Value::Map(_)) {
        left.push(("all of them".to_owned(), "they have no names of events".to_owned()));
    }

    for (event, groups) in entries(hooks) {
        // Codex keeps in there which hooks a person agreed to, and nobody else can do that for them.
        if event == "state" {
            left.push((event.clone(), "it says which hooks this person agreed to".to_owned()));
            continue;
        }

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
            let (matcher, handlers) = match read_group(group) {
                Ok(group) => group,

                Err(why) => {
                    left.push((format!("{event}, group {}", index + 1), why));
                    continue;
                }
            };

            for handler in handlers {
                count += 1;

                let name = format!("{word}_{count}");

                match read_one(scope, &name, word, matcher, handler) {
                    Ok(hook) => found.push(hook),
                    Err(why) => left.push((format!("{event}, number {count}"), why)),
                }
            }
        }
    }

    found
}

/// What the hooks of a group run for, and the hooks. A group with anything else could run for less than what is
/// read here, so none of it is taken then.
fn read_group(group: &Value) -> Result<(&str, &[Value]), String> {
    let is_known = |key: &str| matches!(key, "matcher" | "hooks");

    if let Some((key, _)) = entries(group).iter().find(|(key, _)| !is_known(key)) {
        return Err(format!("it has `{key}`, which a setup has nothing for"));
    }

    let matcher = match get(group, "matcher") {
        Some(matcher) => matcher.as_text().ok_or("its `matcher` is no text")?,
        None => "",
    };

    match get(group, "hooks") {
        Some(Value::List(handlers)) => Ok((matcher, handlers)),
        _ => Err("it has no list of `hooks`".to_owned()),
    }
}

fn read_one(
    scope: Scope,
    name: &str,
    word: &str,
    matcher: &str,
    handler: &Value,
) -> Result<Block, String> {
    let command = get(handler, "command").and_then(Value::as_text);

    let Some(command) =
        command.filter(|_| get(handler, "type").and_then(Value::as_text) == Some("command"))
    else {
        return Err("a setup only has hooks that run a command".to_owned());
    };

    let is_known = |key: &str| {
        matches!(key, "type" | "command" | "timeout")
            || HOOK.iter().any(|own| !own.key.is_empty() && own.key == key)
    };

    // Without one of these, it would run in another way.
    if let Some((key, _)) = entries(handler).iter().find(|(key, _)| !is_known(key)) {
        return Err(format!("it has `{key}`, which a setup has nothing for"));
    }

    let mut own = Vec::new();
    let mut fields = vec![field("on", text(word)), field("run", text(command))];

    // On the others it says nothing.
    if !matches!(matcher, "" | "*") && !WITHOUT_MATCHER.contains(&word) {
        let is_list = word.ends_with("_tool") && is_plain(matcher);
        let (words, rest) = if is_list { tools(matcher) } else { (Vec::new(), matcher.to_owned()) };

        if !words.is_empty() {
            fields.push(field("tools", list(words)));
        }

        if !rest.is_empty() {
            own.push(field("matcher", text(rest)));
        }
    }

    match get(handler, "timeout") {
        Some(Value::Int(seconds)) if *seconds >= 0 => {
            fields.push(field("timeout", Value::Duration(seconds.to_string())));
        }

        Some(_) => return Err("its `timeout` is no whole number of seconds".to_owned()),

        None => {}
    }

    let mut odd = Vec::new();

    own.extend(options::read(scope, &HOOK, handler, &mut odd));

    if let Some((key, _)) = odd.first() {
        return Err(format!("its `{key}` is not what Codex takes there"));
    }

    fields.extend(part(NAME, own));

    Ok(block("hook", name, fields))
}

/// The words for the tools that a list names, and the rest of the list.
fn tools(matcher: &str) -> (Vec<String>, String) {
    let mut words = Vec::new();
    let mut rest = Vec::new();

    for name in matcher.split('|').filter(|name| !name.is_empty()) {
        match TOOLS.iter().find(|(_, names)| names.contains(&name)) {
            Some((word, _)) if words.iter().any(|known| known == word) => {}
            Some((word, _)) => words.push((*word).to_owned()),
            None => rest.push(name),
        }
    }

    (words, rest.join("|"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matcher_names_exactly_the_tools() {
        let hook = |tools: &[&str], more: Option<&str>| {
            let mut fields = Vec::new();

            if !tools.is_empty() {
                fields.push(field("tools", list(tools.iter().map(ToString::to_string))));
            }

            fields.extend(part(
                NAME,
                more.map(|more| field("matcher", text(more))).into_iter().collect(),
            ));

            matcher(&block("hook", "a", fields))
        };

        assert_eq!(hook(&[], None), None);
        assert_eq!(hook(&["edit", "run"], None).unwrap(), "apply_patch|Bash");
        assert_eq!(hook(&["run"], Some("update_plan")).unwrap(), "Bash|update_plan");
        assert_eq!(hook(&["run"], Some("mcp__a__.*")).unwrap(), "^(Bash)$|mcp__a__.*");
        assert_eq!(hook(&[], Some("resume")).unwrap(), "resume");

        assert_eq!(
            tools("Edit|Write|x|Bash"),
            (vec!["edit".to_owned(), "run".to_owned()], "x".to_owned())
        );
    }
}
