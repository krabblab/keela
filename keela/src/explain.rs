//! Says what can stand in the blocks of a setup, for people and for editors.

use keela_types::{BlockField, Kind, PERMISSIONS, WORDS, Words, fields_of, permission_fields};
use serde::Serialize;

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

/// The names that `keela explain` takes.
pub fn names() -> Vec<String> {
    topics().into_iter().map(|(name, ..)| name).collect()
}

pub fn run(name: Option<&str>) -> Report {
    let mut report = Report::new("explain");

    let (title, entries) = match topics().into_iter().find(|(topic, ..)| Some(&**topic) == name) {
        Some((topic, entry, entries)) => (Some(line(&topic, &entry)), entries),
        None => (None, Kind::ALL.map(|kind| plain(kind.word(), about(kind))).to_vec()),
    };

    let width = entries.iter().map(|entry| entry.name.len()).max().unwrap_or_default();

    let listed = entries.iter().map(|entry| {
        let space = " ".repeat(width - entry.name.len());

        format!("  {}{space}  {}", entry.name, described(entry))
    });

    let listed: Vec<_> = listed.collect();
    let gap = if title.is_some() && !listed.is_empty() { Some(String::new()) } else { None };

    report.summary = title.into_iter().chain(gap).chain(listed).collect::<Vec<_>>().join("\n");
    report.explained = Some(entries);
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

fn line(topic: &str, entry: &Entry) -> String {
    format!("{topic}: {}", described(entry))
}

fn described(entry: &Entry) -> String {
    let needed = if entry.needed { ", always there" } else { "" };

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
    }
}
