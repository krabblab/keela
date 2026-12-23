//! Setups that use everything a target says it has, to try a plugin with.

use crate::describe::{Description, OptionType};
use crate::setup::{Block, Field, Part, Place, Value};
use crate::verify::PERMISSIONS;

/// One setup with nothing in it, and one with every field and option of the target.
pub fn samples(target: &Description) -> Vec<Vec<Block>> {
    let targets = Value::List(vec![text(&target.name)]);

    let whole = |kind: &str| {
        let mut block = sample(target, kind, "sample");

        block.fields.insert(0, field("targets", targets.clone()));
        block
    };

    let has = |kind: &str| target.features.iter().any(|feature| feature.of == kind);
    let kinds = ["setup", "agent", "skill", "mcp"].into_iter().filter(|kind| has(kind));

    vec![Vec::new(), kinds.map(whole).collect()]
}

fn sample(target: &Description, kind: &str, name: &str) -> Block {
    let mut fields = Vec::new();

    for feature in target.features.iter().filter(|feature| feature.of == kind) {
        if let Some(value) = value(target, kind, &feature.field, feature.words.as_deref()) {
            fields.push(field(&feature.field, value));
        }
    }

    for (permission, _) in PERMISSIONS {
        let of = format!("{kind}.{permission}");

        let inner: Vec<_> = target
            .features
            .iter()
            .filter(|feature| feature.of == of)
            .map(|feature| field(&feature.field, Value::List(vec![text("sample")])))
            .collect();

        if !inner.is_empty() {
            fields.push(field(permission, Value::Block(block(permission, "", inner))));
        }
    }

    let options: Vec<_> = target
        .options_of(kind)
        .map(|option| field(&option.name, option_value(&option.takes)))
        .collect();

    if !options.is_empty() {
        fields.push(field(&target.name, Value::Block(block(&target.name, "", options))));
    }

    block(kind, name, fields)
}

fn value(target: &Description, kind: &str, name: &str, words: Option<&[String]>) -> Option<Value> {
    let listed = |kind: &str| Value::List(vec![Value::Block(sample(target, kind, "inner"))]);
    let word = |usual: &str| text(words.and_then(<[String]>::first).map_or(usual, String::as_str));

    let events = target.feature("hook", "on").and_then(|feature| feature.words.as_deref());
    let event = events.and_then(<[String]>::first).map_or("after_tool", String::as_str);

    Some(match (kind, name) {
        // Only a hook around a tool can choose one.
        ("hook", "tools") if !event.ends_with("_tool") => return None,
        (_, "tools") => Value::List(vec![word("read")]),
        (_, "budget") => Value::Usd("1.5".to_owned()),
        (_, "timeout") => Value::Duration("90".to_owned()),
        ("agent" | "setup", "skills") => listed("skill"),
        ("agent" | "setup", "mcp") => listed("mcp"),
        ("agent" | "setup", "hooks") => listed("hook"),

        // An agent inside of an agent would never end.
        ("agent", "agents") => Value::List(Vec::new()),
        ("setup", "agents") => listed("agent"),

        // A server is in one place, and most targets can start one here.
        ("mcp", "url") if target.feature("mcp", "run").is_none() => text("https://example.com/mcp"),
        ("mcp", "run") => Value::List(vec![text("sample-server"), text("--quiet")]),
        ("mcp", "environment") => secrets("SAMPLE_TOKEN"),
        ("mcp", _) => return None,
        ("hook", "on") => text(event),
        ("skill", "files") => Value::Map(vec![("notes/more.md".to_owned(), text("More."))]),
        _ => text("Sample \"text\" with {braces}, \\ and\na second line."),
    })
}

fn option_value(takes: &OptionType) -> Value {
    match takes {
        OptionType::Bool => Value::Bool(true),
        OptionType::Int => Value::Int(3),
        OptionType::Text => text("sample"),
        OptionType::Choice(choices) => text(choices.first().map_or("", String::as_str)),
        OptionType::TextList => Value::List(vec![text("sample")]),
        OptionType::TextMap => secrets("SAMPLE_OPTION"),
    }
}

fn secrets(name: &str) -> Value {
    let secret = vec![Part::Text("Bearer ".to_owned()), Part::Secret(name.to_owned())];

    Value::Map(vec![(name.to_owned(), Value::Secret(secret))])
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
