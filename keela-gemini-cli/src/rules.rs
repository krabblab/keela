//! What a person allows, as policies of Gemini CLI.
//!
//! See <https://geminicli.com/docs/reference/policy-engine>. The rule with the highest priority counts, so a limit has a
//! higher one than what is allowed, whatever the order of the setups.

use keela_target::options::Own;
use keela_target::values::{entries, field, get, list, part, text, texts};
use keela_target::{Block, Field, Scope, Value};

use crate::agents::TAKEN;
use crate::options::TOOL_RULES;
use crate::tools::{self, SHELL};

pub const KEY: &str = "rule";

/// Longer than any command that somebody names. Gemini CLI skips a rule with a very long one.
const LONGEST: usize = 500;

/// The modes that a rule can be for.
const MODES: [&str; 4] = ["default", "autoEdit", "yolo", "plan"];

/// The permissions of a setup, each with its decision, its priority, and the option for whole tools.
///
/// There is none for asking about a whole tool, because Gemini CLI does not always do it: not for a server that it
/// trusts, not for a change in the mode `auto_edit`, and not for a command that it takes for harmless.
///
/// Answers that a person gives for good have the priority 950, and must not take a limit back. See
/// <https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/policy/config.ts>.
const KINDS: [(&str, &str, i64, Option<Own>); 3] = [
    ("allow", "allow", 300, Some(TOOL_RULES[0])),
    ("confirm", "ask_user", 970, None),
    ("deny", "deny", 980, Some(TOOL_RULES[1])),
];

/// All rules of a setup.
pub fn write(scope: Scope, setup: &Block) -> Result<Vec<Value>, String> {
    let mut rules = Vec::new();

    for (kind, decision, priority, tools) in KINDS {
        let permission = setup.field(kind).and_then(|field| field.value.as_block());

        if permission.is_some_and(|block| !block.fields.is_empty()) && scope == Scope::Project {
            return Err(format!(
                "no project can have `{kind}`, because Gemini CLI reads no rules of a project. Take it out, or apply \
                 the setup with `--home`"
            ));
        }

        for command in permission.iter().flat_map(|permission| permission.words("run")) {
            look_at(command).map_err(|why| {
                format!(
                    "`run` of `{kind}` in the setup `{}` cannot have {command:?}: {why}",
                    setup.name
                )
            })?;

            rules.push(rule(SHELL, Some(command), decision, priority));
        }

        let Some(tools) = tools else {
            continue;
        };

        for tool in tools.of(scope, setup)?.and_then(texts).unwrap_or_default() {
            if let Some(why) = mistake_in(&tool) {
                return Err(format!("`{}` of the setup `{}`: {why}", tools.name, setup.name));
            }

            rules.push(rule(&tool, None, decision, priority));
        }
    }

    Ok(rules)
}

/// What is wrong with the name of a tool in a rule, which can also be an agent that comes with Gemini CLI.
fn mistake_in(tool: &str) -> Option<String> {
    if TAKEN.contains(&tool) { None } else { tools::mistake_in(tool) }
}

fn look_at(command: &str) -> Result<(), &'static str> {
    if command.trim() != command || command.is_empty() {
        return Err("a command begins and ends with a letter that is no space");
    }

    if command.contains('*') {
        return Err("a command covers whatever it gets already, and `*` means only itself there");
    }

    if command.len() > LONGEST {
        return Err("it is too long, and Gemini CLI would skip the rule");
    }

    Ok(())
}

fn rule(tool: &str, command: Option<&str>, decision: &str, priority: i64) -> Value {
    let command = command.map(|command| ("commandPrefix".to_owned(), text(command)));

    let mut entries = vec![("toolName".to_owned(), text(tool))];

    entries.extend(command);
    entries.push(("decision".to_owned(), text(decision)));
    entries.push(("priority".to_owned(), Value::Int(priority)));

    Value::Map(entries)
}

/// A rule from a file, as far as a setup can have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Which of the kinds it is.
    kind: usize,
    priority: i64,
    /// The commands, or the tools, that it is about.
    commands: Vec<String>,
    tools: Vec<String>,
}

/// Whether Gemini CLI takes a rule. It leaves out the whole file for one that it does not take. See
/// <https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/policy/toml-loader.ts>.
pub fn is_valid(value: &Value) -> bool {
    let has_tool = get(value, "toolName")
        .is_some_and(|tool| texts(tool).is_some() || tool.as_text().is_some());

    let decision = get(value, "decision").and_then(Value::as_text);

    let has_modes = get(value, "modes").is_none_or(|modes| {
        texts(modes).is_some_and(|modes| modes.iter().all(|mode| MODES.contains(&mode.as_str())))
    });

    has_tool
        && has_modes
        && KINDS.iter().any(|(_, known, ..)| decision == Some(*known))
        && matches!(get(value, "priority"), Some(Value::Int(0..=999)))
}

/// Whether a rule holds something back.
pub fn is_limit(value: &Value) -> bool {
    get(value, "decision").and_then(Value::as_text) != Some(KINDS[0].1)
}

/// Reads one rule. Only one that means the same in a setup comes back.
pub fn read(value: &Value) -> Result<Rule, String> {
    const KNOWN: [&str; 4] = ["toolName", "commandPrefix", "decision", "priority"];

    if let Some((key, _)) = entries(value).iter().find(|(key, _)| !KNOWN.contains(&key.as_str())) {
        return Err(format!("it has `{key}`, which a setup has nothing for"));
    }

    let several = |key: &str| match get(value, key) {
        Some(Value::Text(one)) => Ok(vec![one.clone()]),
        Some(all) => texts(all).ok_or_else(|| format!("its `{key}` is no list of texts")),
        None => Ok(Vec::new()),
    };

    let decision = get(value, "decision").and_then(Value::as_text);
    let kind = KINDS.iter().position(|(_, known, ..)| decision == Some(*known));

    let (Some(kind), Some(Value::Int(priority))) = (kind, get(value, "priority")) else {
        return Err("it has no `decision` or no `priority` that Gemini CLI takes".to_owned());
    };

    let commands = several("commandPrefix")?;
    let mut tools = several("toolName")?;

    if get(value, "commandPrefix").is_some() {
        if tools != [SHELL] || commands.is_empty() {
            return Err("its command is for no tool that runs one".to_owned());
        }

        tools.clear();
    }

    if let Some(why) = commands.iter().find_map(|command| look_at(command).err()) {
        return Err(why.to_owned());
    }

    if let Some(why) = tools.iter().find_map(|tool| mistake_in(tool)) {
        return Err(why);
    }

    if KINDS[kind].3.is_none() && !tools.is_empty() {
        return Err("a setup only asks about commands, because Gemini CLI does not always ask about a whole tool".to_owned());
    }

    if commands.is_empty() && tools.is_empty() {
        return Err("it is about nothing".to_owned());
    }

    Ok(Rule { kind, priority: *priority, commands, tools })
}

/// Whether the priorities say the same as in a setup, where each limit counts more than what is allowed.
pub fn are_in_order(rules: &[Rule]) -> bool {
    rules.iter().all(|one| {
        rules.iter().all(|other| one.kind >= other.kind || one.priority < other.priority)
    })
}

/// The fields of a setup for some rules, and the options.
pub fn fields(rules: &[Rule]) -> (Vec<Field>, Vec<Field>) {
    let mut fields = Vec::new();

    let mut own = Vec::new();

    for (index, (kind, _, _, option)) in KINDS.iter().enumerate() {
        let of = |which: fn(&Rule) -> &Vec<String>| {
            let mut found: Vec<String> = Vec::new();

            for one in rules.iter().filter(|rule| rule.kind == index).flat_map(which) {
                if !found.contains(one) {
                    found.push(one.clone());
                }
            }

            found
        };

        let commands = of(|rule| &rule.commands);
        let tools = of(|rule| &rule.tools);

        if !commands.is_empty() {
            fields.extend(part(kind, vec![field("run", list(commands))]));
        }

        if let Some(option) = option.filter(|_| !tools.is_empty()) {
            own.push(field(option.name, list(tools)));
        }
    }

    (fields, own)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_one(rule: serde_json::Value) -> Result<Rule, String> {
        read(&keela_target::values::from_json(&rule).unwrap())
    }

    #[test]
    fn a_rule_that_says_more_is_left_out() {
        for (rule, wanted) in [
            (
                serde_json::json!({ "toolName": SHELL, "commandPrefix": "git", "decision": "allow", "priority": 1, "modes": ["yolo"] }),
                "it has `modes`, which a setup has nothing for",
            ),
            (
                serde_json::json!({ "toolName": "read_file", "decision": "maybe", "priority": 1 }),
                "it has no `decision` or no `priority` that Gemini CLI takes",
            ),
            (
                serde_json::json!({ "toolName": "read_file", "commandPrefix": "git", "decision": "deny", "priority": 1 }),
                "its command is for no tool that runs one",
            ),
        ] {
            assert_eq!(read_one(rule).unwrap_err(), wanted);
        }
    }

    #[test]
    fn a_rule_can_be_about_an_agent_that_comes_along() {
        let rule = serde_json::json!({ "toolName": "codebase_investigator", "decision": "deny", "priority": 1 });

        assert!(read_one(rule).is_ok());
    }

    #[test]
    fn a_mode_that_there_is_not_is_seen() {
        let is_valid = |mode: &str| {
            let rule = serde_json::json!({ "toolName": SHELL, "decision": "allow", "priority": 1, "modes": [mode] });

            super::is_valid(&keela_target::values::from_json(&rule).unwrap())
        };

        assert!(is_valid("autoEdit"));
        assert!(!is_valid("auto_edit"));
    }

    #[test]
    fn an_order_that_a_setup_cannot_have_is_seen() {
        let rule = |decision: &str, priority: i64| {
            read_one(serde_json::json!({ "toolName": SHELL, "commandPrefix": "git", "decision": decision, "priority": priority })).unwrap()
        };

        assert!(are_in_order(&[rule("deny", 9), rule("allow", 1), rule("ask_user", 5)]));
        assert!(!are_in_order(&[rule("deny", 5), rule("allow", 5)]));
        assert!(!are_in_order(&[rule("ask_user", 1), rule("allow", 5)]));
    }
}
