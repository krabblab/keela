//! Says what can stand in the blocks of a setup, for people and for editors.

use keela_types::{BlockField, Kind, PERMISSIONS, WORDS, Words, fields_of, permission_fields};
use serde::Serialize;

use crate::look::{self, BOLD, Branch};
use crate::report::Report;

/// Something with a name, and what it is for.
#[derive(Clone, Serialize)]
pub struct Entry {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub takes: Option<String>,
    pub needed: bool,
    pub note: &'static str,
}

/// What is said about something.
#[derive(Serialize)]
pub struct Explained {
    /// What was asked for. There is none in the list of everything.
    #[serde(flatten)]
    topic: Option<Entry>,
    /// What can stand inside of it.
    inside: Vec<Entry>,
}

/// Everything that can be asked for, with what the answer lists.
fn topics() -> Vec<(String, Entry, Vec<Entry>)> {
    let mut topics = Vec::new();

    for kind in Kind::ALL {
        let mut fields: Vec<_> = fields_of(kind).iter().map(of_field).collect();
        let permissions: Vec<_> = permission_fields().iter().map(of_field).collect();

        if matches!(kind, Kind::Agent | Kind::Setup) {
            for (name, note) in PERMISSIONS {
                fields.push(plain(name, note));
            }
        }

        topics.push((kind.word().to_owned(), plain(kind.word(), about(kind)), fields.clone()));

        for field in fields {
            let inside = match field.takes.as_deref() {
                None => permissions.clone(),
                Some("List<Tool>") => words(Words::Tool),
                Some("Event") => words(Words::Event),
                Some(_) => Vec::new(),
            };

            topics.push((format!("{}.{}", kind.word(), field.name), field, inside));
        }
    }

    topics
}

/// Takes a name that somebody asks for, or says which ones are like it.
pub fn name(asked: &str) -> Result<String, String> {
    let names: Vec<_> = topics().into_iter().map(|(name, ..)| name).collect();

    if names.iter().any(|name| name == asked) {
        return Ok(asked.to_owned());
    }

    let last = |name: &str| name.rsplit('.').next().unwrap_or_default().to_owned();
    let field = last(asked);

    let like = names.iter().filter(|name| {
        let known = last(name);

        known == field || known.strip_suffix('s') == Some(&field)
    });

    let like: Vec<_> = like.map(|name| format!("`{name}`")).collect();

    Err(if like.is_empty() {
        "nothing has this name. `keela explain` lists what there is".to_owned()
    } else {
        format!("nothing has this name. There is {}", like.join(", "))
    })
}

pub fn run(name: Option<&str>) -> Report {
    let mut report = Report::new("explain");

    let (topic, inside) = match topics().into_iter().find(|(topic, ..)| Some(&**topic) == name) {
        Some((name, entry, inside)) => (Some(Entry { name, ..entry }), inside),
        None => (None, Kind::ALL.map(|kind| plain(kind.word(), about(kind))).to_vec()),
    };

    let branches: Vec<_> = inside
        .iter()
        .map(|entry| {
            let takes = entry.takes.as_ref().map(|takes| {
                let needed = if entry.needed { ", required" } else { "" };

                format!("Takes `{takes}`{needed}")
            });

            let lines = std::iter::once(entry.note.to_owned()).chain(takes);

            Branch::with(format!("{BOLD}{}{BOLD:#}", entry.name), lines)
        })
        .collect();

    report.summary = match &topic {
        Some(topic) => {
            let head = look::title(&topic.name);
            let head = format!("{head}{}", described(topic));

            look::groups([head, look::tree(&branches)])
        }

        None => look::groups([
            look::listing("Kinds Of Blocks", &branches),
            "See the fields of one with `keela explain NAME`.".to_owned(),
        ]),
    };

    report.explained = Some(Explained { topic, inside });
    report
}

fn of_field(field: &BlockField) -> Entry {
    Entry {
        name: field.name.to_owned(),
        takes: Some((field.of)().to_string()),
        needed: field.is_needed,
        note: field.note,
    }
}

fn plain(name: &str, note: &'static str) -> Entry {
    Entry { name: name.to_owned(), takes: None, needed: false, note }
}

fn words(of: Words) -> Vec<Entry> {
    let words = WORDS.iter().filter(|(kind, ..)| *kind == of);

    words.map(|(_, name, note)| plain(name, note)).collect()
}

fn described(entry: &Entry) -> String {
    let needed = if entry.needed { ", required" } else { "" };

    match &entry.takes {
        Some(takes) => format!("{}. Takes `{takes}`{needed}", entry.note),
        None => entry.note.to_owned(),
    }
}

fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Agent => "Does one kind of work, and others can hand it some",
        Kind::Setup => "What a person works with directly, in every conversation",
        Kind::Skill => "Something to look up when a task needs it",
        Kind::Hook => "A command that runs whenever something happens",
        Kind::Mcp => "A server that gives an agent more tools",
        Kind::Channel => "Where people write to an agent, such as a chat",
        Kind::Schedule => "Work that begins by itself at some time",
    }
}
