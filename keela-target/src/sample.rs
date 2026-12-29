//! Setups that use everything a target says it has, to try a plugin with.

use crate::describe::{Description, Feature, OptionField, OptionType};
use crate::install::OPTION;
use crate::setup::{Block, Field, Part, Place, Value};
use crate::verify::{PERMISSIONS, is_needed};

/// One setup with nothing in it, and one with every field and option of the target.
pub fn samples(target: &Description) -> [Vec<Block>; 2] {
    let whole = |kind: &str| {
        let mut block = sample(target, kind, &format!("sample-{kind}"));

        block.fields.insert(0, field("targets", Value::List(vec![text(&target.name)])));
        block
    };

    // It can also have only permissions, or only options of its own.
    let has = |kind: &str| {
        let is_of = |feature: &Feature| feature.of.split('.').next() == Some(kind);

        target.features.iter().any(is_of) || target.options.iter().any(|one| one.of == kind)
    };

    // Only these name their targets. Everything else gets there inside of them.
    let kinds = ["setup", "agent"].into_iter().filter(|kind| has(kind));

    [Vec::new(), kinds.map(whole).collect()]
}

/// The whole sample again and again, with one difference each, whose name comes with it: a feature or an
/// option is missing, or has another value when no block is without it.
pub fn differences(target: &Description) -> impl Iterator<Item = (String, Vec<Block>)> {
    let [_, whole] = samples(target);

    let features = target.features.iter().enumerate().filter_map(move |(index, feature)| {
        let Feature { of, field, .. } = feature;

        // An answer has to go to somebody.
        let blocks = if is_needed(of, field) || (of.as_str(), field.as_str()) == ("schedule", "to")
        {
            let other = match field.as_str() {
                "on" => Some(other_event(target)?.to_owned()),
                "platform" => Some(other_platform(feature)?),
                "cron" => Some("5 9 * * *".to_owned()),
                "to" => Some(receivers(target)[1].to_owned()),
                _ => None,
            };

            let mut blocks = whole.clone();

            for block in &mut blocks {
                change(block, of, field, other.as_deref());
            }

            blocks
        } else {
            let mut less = target.clone();

            less.features.remove(index);

            let [_, blocks] = samples(&less);

            blocks
        };

        Some((format!("{of}.{field}"), blocks))
    });

    let options = target.options.iter().enumerate().map(|(index, option)| {
        let mut less = target.clone();

        less.options.remove(index);

        let [_, blocks] = samples(&less);

        (format!("{}.{}.{}", option.of, target.name, option.name), blocks)
    });

    features.chain(options)
}

/// Gives a field another value in every block of a kind.
fn change(block: &mut Block, kind: &str, name: &str, other: Option<&str>) {
    let is_kind = block.kind == kind;

    for field in &mut block.fields {
        match &mut field.value {
            Value::Text(text) if is_kind && field.name == name => match other {
                Some(other) => other.clone_into(text),
                None => text.push_str("/other"),
            },

            Value::List(items) if is_kind && field.name == name => items.push(text("--other")),

            Value::List(items) => {
                for item in items {
                    if let Value::Block(inner) = item {
                        change(inner, kind, name, other);
                    }
                }
            }

            _ => {}
        }
    }
}

/// The events of the target. The ones around a tool come first, because only they can choose tools.
fn events(target: &Description) -> Vec<&str> {
    let words = target.feature("hook", "on").and_then(|feature| feature.words.as_deref());

    let mut events: Vec<_> = match words {
        Some(words) => words.iter().map(String::as_str).collect(),
        None => vec!["after_tool", "before_tool"],
    };

    events.sort_by_key(|event| !event.ends_with("_tool"));
    events
}

/// Another event that takes the same fields.
fn other_event(target: &Description) -> Option<&str> {
    let events = events(target);
    let is_free = target.feature("hook", "tools").is_none();

    events.get(1).copied().filter(|event| is_free || event.ends_with("_tool"))
}

const PEOPLE: [&str; 2] = ["12345", "23456"];
/// Some platforms tell a group from a person by its minus.
const GROUPS: [&str; 2] = ["-67890", "-78901"];

/// Who can get an answer on the channel of a sample.
fn receivers(target: &Description) -> [&'static str; 2] {
    if target.feature("channel", "people").is_some() { PEOPLE } else { GROUPS }
}

/// Another platform, when the target has more than one.
fn other_platform(feature: &Feature) -> Option<String> {
    match &feature.words {
        Some(words) => words.get(1).cloned(),
        None => Some("other-chat".to_owned()),
    }
}

fn sample(target: &Description, kind: &str, name: &str) -> Block {
    let mut fields = Vec::new();

    for feature in target.features.iter().filter(|feature| feature.of == kind) {
        if let Some(value) = value(target, (kind, name), &feature.field, feature.words.as_deref()) {
            fields.push(field(&feature.field, value));
        }
    }

    for (permission, _) in PERMISSIONS {
        let of = format!("{kind}.{permission}");

        let inner: Vec<_> = target
            .features
            .iter()
            .filter(|feature| feature.of == of)
            .map(|feature| field(&feature.field, Value::List(vec![text(name)])))
            .collect();

        if !inner.is_empty() {
            fields.push(field(permission, Value::Block(block(permission, "", inner))));
        }
    }

    let options: Vec<_> = target
        .options_of(kind)
        .map(|option| match &target.install {
            Some(install) if option.name == OPTION.name => {
                field(&option.name, text(install.oldest.as_deref().unwrap_or("1.4.0")))
            }

            _ => field(&option.name, option_value(option)),
        })
        .collect();

    if !options.is_empty() {
        fields.push(field(&target.name, Value::Block(block(&target.name, "", options))));
    }

    block(kind, name, fields)
}

/// A value for a field. It has the name of its block in it, because a plugin may write equal things
/// only once.
fn value(
    target: &Description,
    (kind, of): (&str, &str),
    name: &str,
    words: Option<&[String]>,
) -> Option<Value> {
    let listed =
        |kind: &str| Value::List(vec![Value::Block(sample(target, kind, &format!("{of}-{kind}")))]);

    let has = |field: &str| target.feature("mcp", field).is_some();
    let word = |usual: &str| text(words.and_then(<[String]>::first).map_or(usual, String::as_str));

    let events = events(target);
    let event = events.first().copied().unwrap_or("after_tool");

    Some(match (kind, name) {
        // Only a hook around a tool can choose one.
        ("hook", "tools") if !event.ends_with("_tool") => return None,
        (_, "tools") => Value::List(vec![word("read")]),
        (_, "timeout") => Value::Duration("90".to_owned()),
        ("agent" | "setup", "skills") => listed("skill"),
        // One server starts here and one is elsewhere, for whichever of both the target knows.
        ("agent" | "setup", "mcp") => {
            let mut servers = Vec::new();

            for (place, field, others) in
                [("here", "run", ["url", "headers"]), ("elsewhere", "url", ["run", "environment"])]
            {
                if has(field) {
                    let mut less = target.clone();

                    less.features.retain(|feature| {
                        feature.of != "mcp" || !others.contains(&feature.field.as_str())
                    });

                    servers.push(Value::Block(sample(&less, "mcp", &format!("{of}-{place}"))));
                }
            }

            Value::List(servers)
        }

        ("agent" | "setup", "hooks") => listed("hook"),

        // The one inside has none itself, or this would never end.
        ("agent", "agents") => {
            let mut less = target.clone();

            less.features.retain(|feature| (&*feature.of, &*feature.field) != ("agent", "agents"));

            Value::List(vec![Value::Block(sample(&less, "agent", &format!("{of}-helper")))])
        }

        ("setup", "agents") => listed("agent"),
        ("setup", "schedules") => listed("schedule"),
        ("setup", "memory") => Value::Bool(true),
        // Without it, people have to name the agent, so only this one makes a difference.
        ("channel", "mention") => Value::Bool(false),

        // A schedule answers only where the setup is.
        ("setup", "channels") if target.feature("setup", "schedules").is_some() => {
            let of = [of.to_owned(), format!("{of}-schedule")];

            let channels =
                of.map(|of| Value::Block(sample(target, "channel", &format!("{of}-channel"))));

            Value::List(channels.into())
        }

        ("setup", "channels") => listed("channel"),
        ("schedule", "channels") if target.feature("setup", "channels").is_none() => return None,
        ("schedule", "channels") => listed("channel"),

        ("schedule", "to")
            if target.feature("setup", "channels").is_none()
                || target.feature("schedule", "channels").is_none() =>
        {
            return None;
        }

        ("schedule", "to") => text(receivers(target)[0]),
        ("schedule", "cron") => text("0 8 * * 1-5"),
        ("schedule", "timezone") => text("Europe/Rome"),
        ("channel", "people") => Value::List(PEOPLE.map(text).into()),
        ("channel", "groups") => Value::List(GROUPS.map(text).into()),
        ("channel", "platform") => word("chat"),
        ("channel", "token") => Value::Secret(vec![Part::Secret("SAMPLE_CHAT_TOKEN".to_owned())]),

        // A server is in one place. By itself it is one that starts here, where the target can do that.
        ("mcp", "url" | "headers") if has("run") => return None,
        ("mcp", "url") => text(&format!("https://example.com/{of}")),
        ("mcp", "headers") => secret("Authorization", "Bearer ", "SAMPLE_KEY"),
        ("mcp", "run") => Value::List(vec![text("sample-server"), text(of)]),
        // Some targets only pass a variable on, so this one is nothing but the secret of the same name.
        ("mcp", "environment") => secret("SAMPLE_TOKEN", "", "SAMPLE_TOKEN"),
        ("hook", "on") => text(event),
        ("skill", "files") => Value::Map(vec![("notes/more.md".to_owned(), text("More."))]),
        _ if words.is_some() => word(""),
        // It is a name, so it has one line everywhere. Some targets need to know whose model it is.
        (_, "model") => text(&format!("sample/The \"model\" of {of} with {{braces}} and \\.")),
        _ => text(&format!("The \"{name}\" of {of} with {{braces}}, \\ and\na second line.")),
    })
}

fn option_value(option: &OptionField) -> Value {
    let example = option.example.as_deref().unwrap_or("sample");

    match &option.takes {
        OptionType::Bool => Value::Bool(true),
        // More than the letters of any text here, because it can be the limit of one. Yet no more seconds than a
        // target can take.
        OptionType::Int => Value::Int(300),
        OptionType::Text => text(example),
        OptionType::Choice(choices) => text(choices.first().map_or("", String::as_str)),
        OptionType::TextList => Value::List(vec![text(example)]),
        OptionType::TextMap => Value::Map(vec![("sample".to_owned(), text("sample"))]),
    }
}

/// One entry with a secret, and a text before it when it has one.
fn secret(key: &str, before: &str, name: &str) -> Value {
    let before = (!before.is_empty()).then(|| Part::Text(before.to_owned()));

    let parts = before.into_iter().chain([Part::Secret(name.to_owned())]);

    Value::Map(vec![(key.to_owned(), Value::Secret(parts.collect()))])
}

fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn field(name: &str, value: Value) -> Field {
    Field { name: name.to_owned(), value, is_optional: false, place: Place::default() }
}

fn block(kind: &str, name: &str, fields: Vec<Field>) -> Block {
    Block { kind: kind.to_owned(), name: name.to_owned(), fields, place: Place::default() }
}
