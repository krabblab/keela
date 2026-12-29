//! What Claude Code has for the fields of Keela, and what only it has.

use keela_target::{Description, Feature, Limits, MovedBy, OptionField, OptionType};

use crate::{install, options, places};

/// What a setup calls this target.
pub const NAME: &str = "claude_code";

/// What Claude Code has something for.
///
/// These are left out, so that Keela says it when a setup has one: a subagent has no permissions of its own, and
/// nothing holds a whole conversation to a list of tools.
const FEATURES: [(&str, &[&str]); 8] = [
    (
        "agent",
        &["description", "instructions", "model", "tools", "skills", "mcp", "hooks", "agents"],
    ),
    ("setup", &["instructions", "model", "skills", "mcp", "hooks", "agents"]),
    ("setup.allow", &["read", "write", "run", "connect"]),
    ("setup.confirm", &["read", "write", "run", "connect"]),
    ("setup.deny", &["read", "write", "run", "connect"]),
    ("skill", &["description", "instructions", "files"]),
    ("hook", &["on", "run", "tools", "timeout"]),
    ("mcp", &["run", "environment", "url", "headers"]),
];

pub fn description() -> Description {
    let features = FEATURES.iter().flat_map(|(of, fields)| {
        fields.iter().map(|field| Feature {
            of: (*of).to_owned(),
            field: (*field).to_owned(),
            words: None,
            scope: None,
        })
    });

    Description {
        name: NAME.to_owned(),
        title: "Claude Code".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        features: features.collect(),
        options: all_options(),
        places: places::written(),
        reads: places::read(),
        hiding: Vec::new(),
        locks: Vec::new(),
        programs: Vec::new(),
        takes: None,
        install: Some(install::install()),
        by_hand: None,
        moved_by: vec![MovedBy {
            variable: "CLAUDE_CONFIG_DIR".to_owned(),
            folder: ".claude".to_owned(),
            below: String::new(),
            files: vec![".claude.json".to_owned()],
        }],
    }
}

fn all_options() -> Vec<OptionField> {
    let text_list = |of, name, note| options::describe(of, name, OptionType::TextList, note);

    let special = [
        text_list(
            "setup",
            "allow_rules",
            "What it does without a question, as rules of Claude Code",
        ),
        limit(
            Limits::NotEmpty,
            text_list("setup", "ask_rules", "What it does once somebody agrees, as rules"),
        ),
        limit(
            Limits::NotEmpty,
            text_list("setup", "deny_rules", "What it never does, as rules of Claude Code"),
        ),
        text_list("setup", "additional_directories", "More folders to work in"),
        text_list(
            "setup",
            "plugins",
            "Plugins to turn on, as in name@marketplace, or off with name@marketplace=off. Without @, it is one of \
             claude-plugins-official",
        ),
        text_list(
            "setup",
            "marketplaces",
            "Where plugins come from, as in name=owner/repository, name=https://..., or name=./folder",
        ),
        options::describe(
            "setup",
            "environment",
            OptionType::TextMap,
            "Variables for it and for everything that it starts",
        ),
        options::describe(
            "setup",
            "status_line",
            OptionType::Text,
            "A command that prints the line below the prompt",
        ),
        limit(
            Limits::NotEmpty,
            text_list("agent", "other_tools", "More of the only tools it has, by their names"),
        ),
        options::describe(
            "hook",
            "matcher",
            OptionType::Text,
            "What else it runs for, by the names of tools, or a pattern for them or for another event",
        ),
    ];

    let of = |of: &'static str, all: &'static [options::Own]| {
        all.iter().map(move |own| own.describe(of))
    };

    let mut all: Vec<_> = special
        .into_iter()
        .chain(of("setup", &options::SETTINGS))
        .chain(of("agent", &options::AGENT))
        .chain(of("skill", &options::SKILL))
        .chain(of("hook", &options::HOOK))
        .collect();

    // People read them for one kind of block after another.
    all.sort_by_key(|option| {
        ["setup", "agent", "skill", "hook"].iter().position(|of| *of == option.of)
    });

    all
}

fn limit(limits: Limits, option: OptionField) -> OptionField {
    OptionField { limits: Some(limits), ..option }
}
