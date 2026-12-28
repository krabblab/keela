//! Agents, each in a file of its own.
//!
//! See <https://opencode.ai/docs/agents>.

use keela_target::values::{block, entries, field, get, list, part, text};
use keela_target::{Block, Refused, Scope, Value, frontmatter, options};

use crate::describe::NAME;
use crate::options::{AGENT, AGENT_RULES, MODE};
use crate::rules::{self, Only, Rule};
use crate::{places, settings};

pub const NOTHING: &str = "a setup has nothing for this field of an agent";

/// What an agent is without a word about it.
const DEFAULT: &str = "subagent";
/// What OpenCode takes a file for that says nothing.
const UNSAID: &str = "primary";

/// Those that come with OpenCode. A file with one of these names changes that one, and says only what it changes.
const SHIPPED: [&str; 4] = ["build", "plan", "general", "explore"];

/// The file of an agent. The files of what it needs are for others to write.
///
/// `shared` are the rules of the setups, and `servers` the names of all servers there.
pub fn write(
    scope: Scope,
    agent: &Block,
    shared: &[Rule],
    servers: &[&str],
) -> Result<String, Refused> {
    let Block { name, .. } = agent;
    let word = |field: &str| agent.field(field).and_then(|field| field.value.as_text());

    let mut fields = Vec::new();
    let mut add = |key: &str, value: Value| fields.push((key.to_owned(), value));

    if let Some(description) = word("description") {
        add("description", text(description));
    }

    let default = (!is_shipped(name)).then(|| text(DEFAULT));

    if let Some(mode) = MODE.of(agent)?.cloned().or(default) {
        add("mode", mode);
    }

    if let Some(model) = word("model") {
        settings::check_model(&format!("the agent `{name}`"), model)?;
        add("model", text(model));
    }

    for (key, value) in options::write(&AGENT, agent)? {
        if !is_taken(&key[0], &value) {
            let why = format!(
                "the agent `{name}` has another `{}` than OpenCode takes. The steps are at least 1, and a color \
                 is one like `#ff8800`",
                key[0]
            );

            return Err(Refused::field(format!("{NAME}.{}", key[0]), why));
        }

        add(&key.join("."), value);
    }

    let mut all = Vec::new();

    if agent.field("tools").is_some() {
        let given = |field: &str| agent.listed(field).map(|one| one.name.clone()).collect();

        let only = Only {
            tools: agent.words("tools").map(str::to_owned).collect(),
            skills: given("skills"),
            servers: given("mcp"),
            agents: given("agents"),
        };

        look_at_servers(name, &only.servers, servers).map_err(|why| Refused::field("mcp", why))?;
        all = rules::only(&places::skills(scope), scope, &only, shared);
    }

    all.extend(rules::own(&AGENT_RULES, agent)?);

    if !all.is_empty() {
        add(rules::KEY, rules::values(&all));
    }

    Ok(frontmatter::write(&fields, word("instructions").unwrap_or_default()))
}

fn is_shipped(name: &str) -> bool {
    SHIPPED.contains(&name)
}

/// OpenCode would leave the whole file out for a value that it does not take.
fn is_taken(key: &str, value: &Value) -> bool {
    match (key, value) {
        ("steps", Value::Int(steps)) => *steps > 0,

        ("color", Value::Text(color)) => color.strip_prefix('#').is_some_and(|digits| {
            digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
        }),

        _ => true,
    }
}

/// A rule for the tools of `shop` would also count for those of `shop_admin`.
fn look_at_servers(agent: &str, own: &[String], all: &[&str]) -> Result<(), String> {
    for name in own {
        let is_near = |other: &&&str| {
            other.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('_'))
                && !own.iter().any(|own| own == **other)
        };

        if let Some(other) = all.iter().find(is_near) {
            return Err(format!(
                "the agent `{agent}` has the server `{name}` and not `{other}`, and a rule of OpenCode for the \
                 first one counts for both. Give one of them another name"
            ));
        }
    }

    Ok(())
}

/// Reads one agent. `shared` are the rules of the setup, and `skills` and `servers` what it has.
pub fn read(
    scope: Scope,
    (stem, file): (&str, &str),
    shared: &[Rule],
    (skills, servers): (&[Block], &[Block]),
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let document = frontmatter::read(file, &[])?;
    let found = Value::Map(document.fields);

    let word = |key: &str| match get(&found, key).map(Value::as_text) {
        Some(Some(text)) => Ok(Some(text)),
        Some(None) => Err(format!("its `{key}` is no text")),
        None => Ok(None),
    };

    // Without what holds it back, the agent could do more than before.
    if let Some(key) = ["tools", "permission"].into_iter().find(|key| get(&found, key).is_some()) {
        return Err(format!("its `{key}` is in the form of OpenCode 1. Write it as `permissions`"));
    }

    if get(&found, "disabled").is_some_and(|value| *value != Value::Bool(false)) {
        return Err("it is turned off".to_owned());
    }

    let mut fields = Vec::new();
    let mut own = Vec::new();

    if let Some(description) =
        word("description")?.map(str::trim_end).filter(|text| !text.is_empty())
    {
        fields.push(field("description", text(description)));
    }

    let body = document.body.trim_matches('\n');

    if !body.is_empty() {
        fields.push(field("instructions", text(body)));
    }

    let name = word("name")?.unwrap_or(stem);
    let model = word("model")?;

    // OpenCode puts the two together.
    let variant = word("variant")?.filter(|_| model.is_some_and(|model| !model.contains('#')));

    if let Some(model) = model {
        let model =
            variant.map_or_else(|| model.to_owned(), |variant| format!("{model}#{variant}"));

        settings::check_model("it", &model).map_err(|refused| refused.to_string())?;
        fields.push(field("model", text(&model)));
    }

    let mode = match word("mode")? {
        Some(mode) if mode == DEFAULT && !is_shipped(name) => None,
        None if is_shipped(name) => None,

        mode => Some(text(mode.unwrap_or(UNSAID))),
    };

    if let Some(mode) = mode {
        own.push(MODE.read(scope, &mode).map_err(|_| "its `mode` is none that OpenCode has")?);
    }

    if let Some(value) = get(&found, rules::KEY) {
        let all = rules::of_values(value).ok_or(
            "its `permissions` have a rule that a setup cannot show, and without it the agent could do more",
        )?;

        let folder = places::skills(scope);

        match rules::read_only(&folder, scope, &all, shared, (skills, servers)) {
            Some(only) => {
                let named = |names: &[String], all: &[Block]| {
                    let one = |name: &String| all.iter().find(|one| one.name == *name).cloned();

                    names.iter().filter_map(one).map(Value::Block).collect::<Vec<_>>()
                };

                let skills = named(&only.skills, skills);
                let servers = named(&only.servers, servers);

                fields.push(field("tools", list(only.tools)));

                for (name, blocks) in [("skills", skills), ("mcp", servers)] {
                    if !blocks.is_empty() {
                        fields.push(field(name, Value::List(blocks)));
                    }
                }
            }

            None => own.extend(rules::option(&AGENT_RULES, &all)),
        }
    }

    for one in options::read(scope, &AGENT, &found, left) {
        if is_taken(&one.name, &one.value) {
            own.push(one);
        } else {
            left.push((one.name, "it is not what OpenCode takes there".to_owned()));
        }
    }

    for (key, _) in entries(&found) {
        let is_read =
            matches!(key.as_str(), "name" | "description" | "model" | "mode" | "disabled")
                || key == rules::KEY
                || key == "variant" && variant.is_some()
                || AGENT.iter().any(|own| own.key == key);

        if !is_read {
            let why = match key.as_str() {
                "request" => "it goes along with each question to the model, and can have a secret",
                "system" => "the text below these fields counts instead",
                _ => NOTHING,
            };

            left.push((key.clone(), why.to_owned()));
        }
    }

    fields.extend(part(NAME, own));

    Ok(block("agent", name, fields))
}
