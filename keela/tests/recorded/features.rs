//! The page that says what each target has, made from what the plugins say about themselves.

use std::collections::BTreeSet;
use std::fmt::Write;

use keela_host::Plugin;

use keela_target::{
    Description, FIELDS, Feature, OptionField, PERMISSION_FIELDS, PERMISSIONS, Scope,
};

use keela_types::{Kind, WORDS, fields_of};

use crate::{compare, plugins, repository};

const PAGE: &str = "keela-handbook/targets/features.md";

const BEGIN: &str = "# What Each Target Has

<!-- `make record` makes this page from what the plugins say about themselves. Do not change it by hand. -->

What a [setup](../language/setups.md) can say, and which agent has something for it:

- **Yes**: the target has it.
- **In part**: it has some of it, and the words below the table say what.
- **No**: it has nothing for it, and Keela leaves it out and says so, or stops when it is a limit.

**Yes means that something arrives, not that it works the same.** The `skills`, `mcp`, and `agents` of an agent can reach the whole
conversation. A `model` is passed on as it stands, so choose one that each target has.

**Before you move a setup, look at its blocks for one target.** Another target does not read them. `keela check` names those that hold limits,
and not the others, such as a model or a color.

**No does not mean that a target has no limits.** Codex has `sandbox_mode`, and Krabb has `preset`, each in its own block. Krabb keeps
its instructions in its own home, where `krabb hatch` changes them.

A few rules only show in `keela plan`, such as a setting that a target does not read in a project. The page of each target
has them, and how it does what stands here.
";

/// How much a target has, and what is missing when that is only a part.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Has {
    All,
    Part(String),
    Nothing,
}

impl Has {
    fn word(&self) -> &'static str {
        match self {
            Self::All => "Yes",
            Self::Part(_) => "In part",
            Self::Nothing => "No",
        }
    }

    /// The same when a setup can only have it in one place.
    fn only_in(self, scope: Option<Scope>) -> Self {
        let place = match scope {
            Some(Scope::Project) => "only in a project",
            Some(Scope::Home) => "only at home",
            None => return self,
        };

        match self {
            Self::All => Self::Part(format!("it has all {place}")),
            Self::Part(what) => Self::Part(format!("{place}, {what}")),
            Self::Nothing => Self::Nothing,
        }
    }
}

struct Row {
    name: &'static str,
    has: Vec<Has>,
}

#[test]
fn the_page_says_what_each_plugin_describes() {
    let Some(plugins) = plugins() else { return };

    let described: Vec<_> = plugins
        .iter()
        .map(|program| Plugin::new(&program.path, Vec::new()).describe().unwrap())
        .collect();

    compare(&repository().join(PAGE), &page(&described));
}

fn page(targets: &[Description]) -> String {
    let mut page = BEGIN.to_owned();

    page.push_str("\n## Targets\n\n");

    for target in targets {
        let Description { name, title, version, .. } = target;
        let link = name.replace('_', "-");

        let _ = writeln!(
            page,
            "- [{title}]({link}.md) is `{name}` in a setup. Its plugin has the version {version}, and works {}.",
            places(target)
        );
    }

    for kind in Kind::ALL {
        let (title, anchor) = heading(kind);
        let _ = write!(page, "\n## {title}\n\nThe fields of [`{}`]({anchor}).\n\n", kind.word());

        page.push_str(&table(&rows(kind, targets), targets));
    }

    page.push_str(&options(targets));
    page
}

fn heading(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Agent => ("Agents", "../language/setups.md#agents"),
        Kind::Setup => ("Setups", "../language/setups.md#setups"),
        Kind::Skill => ("Skills", "../language/setups.md#skills"),
        Kind::Hook => ("Hooks", "../language/setups.md#hooks"),
        Kind::Mcp => ("MCP Servers", "../language/setups.md#mcp-servers"),
        Kind::Channel => ("Channels", "../language/setups.md#channels"),
        Kind::Schedule => ("Schedules", "../language/setups.md#schedules"),
    }
}

fn places(target: &Description) -> &'static str {
    match [Scope::Project, Scope::Home].map(|scope| has_place(target, scope)) {
        [true, true] => "in a project and at home",
        [true, false] => "only in a project",
        [false, true] => "only at home",
        [false, false] => "nowhere",
    }
}

fn has_place(target: &Description, scope: Scope) -> bool {
    target.places.iter().any(|place| place.scope == scope)
}

fn rows(kind: Kind, targets: &[Description]) -> Vec<Row> {
    let (_, fields) = FIELDS.iter().find(|(name, _)| *name == kind.word()).unwrap();

    // Keela itself reads `targets`, and no plugin gets it.
    let mut rows: Vec<_> = fields
        .iter()
        .filter(|name| **name != "targets")
        .map(|name| Row {
            name,
            has: targets.iter().map(|target| field(target, kind, name)).collect(),
        })
        .collect();

    if matches!(kind, Kind::Agent | Kind::Setup) {
        rows.extend(PERMISSIONS.iter().map(|(name, _)| Row {
            name,
            has: targets.iter().map(|target| permission(target, kind, name)).collect(),
        }));
    }

    rows
}

fn feature<'d>(target: &'d Description, of: &str, field: &str) -> Option<&'d Feature> {
    target.features.iter().find(|feature| feature.of == of && feature.field == field)
}

fn field(target: &Description, kind: Kind, name: &str) -> Has {
    let Some(feature) = feature(target, kind.word(), name) else { return Has::Nothing };

    let has = match &feature.words {
        Some(known) => {
            let all = words(kind, name);

            // The language has no words for it, such as the names of chats, so the target brings its own.
            if all.is_empty() {
                let known: Vec<_> = known.iter().map(String::as_str).collect();

                Has::Part(format!("it has {}", listed(&known)))
            } else {
                some_of(&all, |word| known.iter().any(|known| known == word))
            }
        }

        None => Has::All,
    };

    has.only_in(feature.scope)
}

/// Every word that a field can have, such as the tools.
fn words(kind: Kind, name: &str) -> Vec<&'static str> {
    let field = fields_of(kind).iter().find(|field| field.name == name).unwrap();
    let takes = (field.of)().to_string();

    let fitting = WORDS.iter().filter(|(of, ..)| takes.contains(&*of.type_name().to_string()));

    fitting.map(|(_, word, _)| *word).collect()
}

fn permission(target: &Description, kind: Kind, name: &str) -> Has {
    let of = format!("{}.{name}", kind.word());

    let has = some_of(&PERMISSION_FIELDS, |field| feature(target, &of, field).is_some());
    let scopes = target.features.iter().filter(|feature| feature.of == of).map(|one| one.scope);

    // One that has a part of it for both, and another part for one, has no word here yet.
    let scopes: Vec<_> = scopes.collect();

    assert!(scopes.windows(2).all(|two| two[0] == two[1]), "{of} of {}", target.name);

    has.only_in(scopes.first().copied().flatten())
}

fn some_of(all: &[&'static str], is_there: impl Fn(&str) -> bool) -> Has {
    let (there, missing): (Vec<_>, Vec<_>) = all.iter().partition(|one| is_there(one));

    match (there.is_empty(), missing.is_empty()) {
        (_, true) => Has::All,
        (true, _) => Has::Nothing,
        _ => Has::Part(format!("it has {}, and nothing for {}", listed(&there), listed(&missing))),
    }
}

fn listed(names: &[&str]) -> String {
    let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();

    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, [first])) => format!("{first} and {last}"),
        Some((last, others)) => format!("{}, and {last}", others.join(", ")),
        None => String::new(),
    }
}

/// Each cell is a word, so nobody needs a color or a sign to read it.
fn table(rows: &[Row], targets: &[Description]) -> String {
    let titles: Vec<_> = targets.iter().map(|target| target.title.as_str()).collect();

    let mut text =
        format!("| Field | {} |\n| --- |{}\n", titles.join(" | "), " --- |".repeat(targets.len()));

    for Row { name, has } in rows {
        let words: Vec<_> = has.iter().map(Has::word).collect();
        let _ = writeln!(text, "| `{name}` | {} |", words.join(" | "));
    }

    text.push_str("\nThe same in words:\n\n");

    for (index, title) in titles.iter().enumerate() {
        let _ = writeln!(text, "- {title} {}", in_words(rows, index));
    }

    text
}

/// What a row of the table says, for a screen that does not show all of its columns at once.
fn in_words(rows: &[Row], target: usize) -> String {
    let lacks: Vec<_> =
        rows.iter().filter(|row| row.has[target] == Has::Nothing).map(|row| row.name).collect();

    if lacks.len() == rows.len() {
        return "has nothing for any of it.".to_owned();
    }

    let parts = rows.iter().filter_map(|row| match &row.has[target] {
        Has::Part(why) => Some(format!(" Of `{}`, {why}.", row.name)),
        _ => None,
    });

    let parts: String = parts.collect();

    match (lacks.is_empty(), parts.is_empty()) {
        (true, true) => "has all of it.".to_owned(),
        (true, false) => format!("has something for all of it.{parts}"),
        (false, _) => format!("has nothing for {}.{parts}", listed(&lacks)),
    }
}

fn options(targets: &[Description]) -> String {
    let count = |target: &Description, scope| match target.in_scope(scope).options.len() {
        _ if !has_place(target, scope) => "None".to_owned(),
        0 => "None".to_owned(),
        count => count.to_string(),
    };

    let mut text = "\n## Options Of One Target\n
What only one target has stands in a block with its name, and nobody else reads it. The page of the target explains each option. This is how
many there are, because a project cannot have all of them.\n
| Target | Project | Home |\n| --- | --- | --- |\n"
        .to_owned();

    for target in targets {
        let [project, home] = [Scope::Project, Scope::Home].map(|scope| count(target, scope));
        let _ = writeln!(text, "| {} | {project} | {home} |", target.title);
    }

    for (scope, only) in [(Scope::Project, "Only in a project"), (Scope::Home, "Only at home")] {
        let lines: Vec<_> = targets.iter().filter_map(|target| only_in(target, scope)).collect();

        if !lines.is_empty() {
            let _ = write!(text, "\n{only}:\n\n{}", lines.concat());
        }
    }

    text
}

fn only_in(target: &Description, scope: Scope) -> Option<String> {
    let only = |option: &&OptionField| option.scope == Some(scope);

    // Several kinds of blocks can have an option with the same name.
    let names: BTreeSet<_> =
        target.options.iter().filter(only).map(|option| option.name.as_str()).collect();

    let names: Vec<_> = names.into_iter().collect();

    (!names.is_empty()).then(|| format!("- {}: {}.\n", target.title, listed(&names)))
}

/// A target that has some of everything, so that each word of the page is there once.
#[test]
fn a_part_says_what_is_missing() {
    let feature = |of: &str, field: &str, words: Option<&[&str]>| Feature {
        of: of.to_owned(),
        field: field.to_owned(),
        words: words.map(|words| words.iter().map(|word| (*word).to_owned()).collect()),
        scope: None,
    };

    let target: Description = serde_json::from_value(serde_json::json!({
        "name": "desk", "title": "Desk", "version": "1.2", "features": [],
        "options": [
            { "of": "setup", "name": "light", "takes": "bool", "note": "Light", "scope": "home" },
            { "of": "agent", "name": "light", "takes": "bool", "note": "Light", "scope": "home" },
            { "of": "setup", "name": "chair", "takes": "bool", "note": "Chair" },
        ],
        "places": [{ "scope": "home", "path": ".desk/" }],
    }))
    .unwrap();

    let target = Description {
        features: vec![
            feature("agent", "tools", Some(&["read", "run"])),
            feature(
                "hook",
                "tools",
                Some(&["read", "search", "edit", "run", "fetch", "web_search"]),
            ),
            feature("hook", "on", Some(&["finish"])),
            feature("skill", "description", None),
            feature("skill", "instructions", None),
            feature("skill", "files", None),
            feature("setup.deny", "read", None),
            feature("setup.deny", "run", None),
            Feature { scope: Some(Scope::Home), ..feature("setup.allow", "run", None) },
            Feature { scope: Some(Scope::Home), ..feature("setup", "model", None) },
        ],
        ..target
    };

    let page = page(&[target]);

    for line in [
        "- [Desk](desk.md) is `desk` in a setup. Its plugin has the version 1.2, and works only at home.\n",
        "| Field | Desk |\n| --- | --- |\n| `description` | No |\n",
        "| `tools` | In part |\n",
        " Of `tools`, it has `read` and `run`, and nothing for `search`, `edit`, `fetch`, and `web_search`.\n",
        "- Desk has nothing for `run` and `timeout`. Of `on`, it has `finish`, and nothing for `start`, `prompt`, \
         `before_tool`, `after_tool`, and `end`.\n",
        "| `tools` | Yes |\n",
        "| `deny` | In part |\n",
        " Of `deny`, it has `read` and `run`, and nothing for `write` and `connect`.\n",
        " Of `allow`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`.",
        " Of `model`, it has all only at home.",
        "- Desk has all of it.\n",
        "| `headers` | No |\n\nThe same in words:\n\n- Desk has nothing for any of it.\n",
        "| Desk | None | 3 |\n\nOnly at home:\n\n- Desk: `light`.\n",
    ] {
        assert!(page.contains(line), "{line}\n{page}");
    }

    assert!(!page.contains("`targets`"));
}
