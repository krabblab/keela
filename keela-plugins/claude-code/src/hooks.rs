//! Hooks, which settings and subagents write in the same way.
//!
//! See <https://code.claude.com/docs/en/hooks#configuration>.

use keela_target::{Block, Refused, Value};

use crate::describe::NAME;
use crate::options::{self, HOOK};
use crate::tools;
use crate::values::{block, entries, field, get, list, option, part, text};

/// The events of Keela, and what they are called there.
const EVENTS: [(&str, &str); 6] = [
    ("start", "SessionStart"),
    ("prompt", "UserPromptSubmit"),
    ("before_tool", "PreToolUse"),
    ("after_tool", "PostToolUse"),
    ("finish", "Stop"),
    ("end", "SessionEnd"),
];

/// The events that a subagent has while it works. Its file could name others, which never happen there. See
/// <https://code.claude.com/docs/en/sub-agents#hooks-in-subagent-frontmatter>.
const OF_AGENTS: [&str; 3] = ["before_tool", "after_tool", "finish"];

/// The event of a hook, and its group with the one command.
pub fn write(hook: &Block, agent: Option<&str>) -> Result<(String, Value), Refused> {
    let word = hook.field("on").and_then(|field| field.value.as_text()).unwrap_or_default();

    let (_, event) = EVENTS.iter().find(|(known, _)| *known == word).ok_or_else(|| {
        Refused::field(
            "on",
            format!("the hook `{}` waits for `{word}`, which nothing here is", hook.name),
        )
    })?;

    if let Some(agent) = agent
        && !OF_AGENTS.contains(&word)
    {
        return Err(Refused::field(
            "on",
            format!(
                "the hook `{}` of the agent `{agent}` waits for `{word}`, which never happens in a subagent. \
                 Give the hook to a setup",
                hook.name
            ),
        ));
    }

    if option(hook, "condition").is_some() && !word.ends_with("_tool") {
        return Err(Refused::field(
            "claude_code.condition",
            format!(
                "the hook `{}` has a `condition`, and Claude Code never runs one with that on `{word}`",
                hook.name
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
        if seconds.starts_with('-') {
            return Err(Refused::field(
                "timeout",
                format!(
                    "the hook `{}` has a `timeout` of {seconds} seconds, and nothing ends before it starts. Give it \
                     another one",
                    hook.name
                ),
            ));
        }

        let seconds = seconds.parse().map_or_else(|_| Value::Decimal(seconds.clone()), Value::Int);

        handler.push(("timeout".to_owned(), seconds));
    }

    handler.extend(options::write(&HOOK, hook));

    let mut group = Vec::new();

    if let Some(matcher) = matcher(hook) {
        group.push(("matcher".to_owned(), text(matcher)));
    }

    group.push(("hooks".to_owned(), Value::List(vec![Value::Map(handler)])));

    Ok(((*event).to_owned(), Value::Map(group)))
}

/// What a hook runs for. Nothing comes back for one that always runs.
fn matcher(hook: &Block) -> Option<String> {
    let names = tools::names(hook.words("tools"));
    let more = option(hook, "matcher").and_then(Value::as_text);

    match more {
        None if names.is_empty() => None,
        None => Some(names.join("|")),
        Some(more) if names.is_empty() => Some(more.to_owned()),
        Some(more) if is_plain(more) => Some(format!("{}|{more}", names.join("|"))),
        // A pattern is looked for anywhere in a name, so the names need an end.
        Some(more) => Some(format!("^({})$|{more}", names.join("|"))),
    }
}

/// Whether a matcher is a list of names and no pattern.
fn is_plain(matcher: &str) -> bool {
    matcher.chars().all(|c| c.is_ascii_alphanumeric() || "_- ,|".contains(c))
}

/// Reads all hooks that something has. What no block can say goes to `left`, with its place and the reason.
pub fn read(hooks: &Value, left: &mut Vec<(String, String)>) -> Vec<Block> {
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

                match read_one(&name, word, matcher, handler) {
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

fn read_one(name: &str, word: &str, matcher: &str, handler: &Value) -> Result<Block, String> {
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

    let mut odd = Vec::new();
    let mut own = Vec::new();

    let mut fields = vec![field("on", text(word)), field("run", text(command))];

    if !matches!(matcher, "" | "*") {
        let is_list = word.ends_with("_tool") && is_plain(matcher);

        let (words, rest) = if is_list {
            let names = matcher.split(['|', ',']).map(str::trim).filter(|name| !name.is_empty());

            tools::words(names.map(str::to_owned).collect())
        } else {
            (Vec::new(), vec![matcher.to_owned()])
        };

        if !words.is_empty() {
            fields.push(field("tools", list(words)));
        }

        if !rest.is_empty() {
            own.push(field("matcher", text(rest.join("|"))));
        }
    }

    match get(handler, "timeout") {
        Some(Value::Int(seconds)) => {
            fields.push(field("timeout", Value::Duration(seconds.to_string())));
        }

        Some(Value::Decimal(seconds)) => {
            fields.push(field("timeout", Value::Duration(seconds.clone())));
        }

        Some(_) => odd.push("timeout".to_owned()),

        None => {}
    }

    own.extend(options::read(&HOOK, handler, &mut odd));

    if let Some(key) = odd.first() {
        return Err(format!("its `{key}` is not what Claude Code takes there"));
    }

    fields.extend(part(NAME, own));

    Ok(block("hook", name, fields))
}

/// The hooks of a subagent, by their events.
pub fn write_all(agent: &Block) -> Result<Option<Value>, Refused> {
    let mut events: Vec<(String, Value)> = Vec::new();

    for hook in agent.listed("hooks") {
        let (event, group) = write(hook, Some(&agent.name)).map_err(|refused| refused.of(hook))?;

        match events.iter_mut().find(|(known, _)| *known == event) {
            Some((_, Value::List(groups))) => groups.push(group),
            _ => events.push((event, Value::List(vec![group]))),
        }
    }

    Ok((!events.is_empty()).then_some(Value::Map(events)))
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
        assert_eq!(hook(&["edit"], None).unwrap(), "Edit|Write");
        assert_eq!(hook(&["run"], Some("PowerShell")).unwrap(), "Bash|PowerShell");
        assert_eq!(hook(&["read"], Some("mcp__a__.*")).unwrap(), "^(Read)$|mcp__a__.*");
        assert_eq!(hook(&[], Some("resume")).unwrap(), "resume");
    }

    #[test]
    fn a_hook_that_would_never_run_is_refused() {
        let hook = |on: &str, own: Vec<_>| {
            let mut fields = vec![field("on", text(on)), field("run", text("true"))];

            fields.extend(part(NAME, own));
            block("hook", "tidy", fields)
        };

        assert_eq!(
            write(&hook("start", Vec::new()), Some("a")).unwrap_err().to_string(),
            "the hook `tidy` of the agent `a` waits for `start`, which never happens in a subagent. Give the \
             hook to a setup"
        );

        assert_eq!(
            write(&hook("finish", vec![field("condition", text("Bash"))]), None)
                .unwrap_err()
                .to_string(),
            "the hook `tidy` has a `condition`, and Claude Code never runs one with that on `finish`"
        );
    }

    #[test]
    fn a_list_that_is_none_is_told() {
        let mut left = Vec::new();
        let hooks = Value::Map(vec![("Stop".to_owned(), text("x"))]);

        assert_eq!(read(&hooks, &mut left), []);
        assert_eq!(left, [("Stop".to_owned(), "it is no list".to_owned())]);
    }
}
