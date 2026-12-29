//! Turns the files of OpenCode into blocks.

use std::collections::BTreeMap;

use keela_target::skills::NO_FIELD;
use keela_target::values::{block, entries, field, get, part, text, texts};
use keela_target::{Block, Draft, Existing, Export, Field, Scope, Value, json};

use crate::describe::{NAME, TITLE, description};
use crate::rules::{self, Rule};
use crate::{agents, config, instructions, places, servers, settings, skills};

/// More servers than anybody has in one file. Keela refuses an export with thousands of parts, and then nothing at all
/// would come out of it.
const MOST_SERVERS: usize = 100;

/// The reasons that only say that a setup has no field for something.
const PLAIN: [&str; 4] = [agents::NOTHING, servers::NOTHING, settings::NOTHING, NO_FIELD];

/// What a person has beside agents becomes one setup, which needs a name.
fn name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Home => "personal",
    }
}

pub fn export(scope: Scope, files: &[Existing]) -> Export {
    let mut reader = Reader { scope, draft: Draft::new(description(), &PLAIN) };

    let merged = reader.configuration(files);

    let (instructions, others) = reader.instructions(files, &merged);
    let servers = reader.servers(&merged);
    let skills = reader.skills(files);
    let (settings, rules) = reader.settings(&merged);

    let (model, after): (Vec<_>, Vec<_>) =
        settings.into_iter().partition(|field| field.name == "model");

    let listed = |name: &str, blocks: &[Block]| {
        let blocks: Vec<_> = blocks.iter().cloned().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    let fields: Vec<_> = instructions
        .map(|instructions| field("instructions", text(instructions)))
        .into_iter()
        .chain(model)
        .chain(listed("skills", &skills))
        .chain(listed("mcp", &servers))
        .chain(after)
        .collect();

    let mut blocks: Vec<_> =
        (!fields.is_empty()).then(|| block("setup", name(scope), fields)).into_iter().collect();

    blocks.extend(others);
    blocks.extend(reader.agents(files, &rules, (&skills, &servers)));
    reader.others(files);

    Export { blocks, left: reader.draft.into_left() }
}

/// All configurations together, as OpenCode sees them.
#[derive(Default)]
struct Merged {
    settings: Vec<(String, Value)>,
    servers: Vec<(String, Value)>,
    /// The file that each setting, and each server, comes from at last.
    from: BTreeMap<String, String>,
}

impl Merged {
    fn from(&self, key: &str) -> &str {
        self.from.get(key).map_or("", String::as_str)
    }

    fn set(&mut self, path: &str, key: &str, value: &Value) {
        self.from.insert(key.to_owned(), path.to_owned());

        let known = self.settings.iter_mut().find(|(known, _)| known == key);

        match (known, value) {
            // The rules and the instructions of one file come after those of the other.
            (Some((_, Value::List(all))), Value::List(more))
                if matches!(key, rules::KEY | instructions::KEY) =>
            {
                all.extend(more.iter().cloned());
            }

            (Some((_, known)), value) => known.clone_from(value),
            (None, value) => self.settings.push((key.to_owned(), value.clone())),
        }
    }

    fn add_server(&mut self, path: &str, name: &str, server: &Value) {
        self.from.insert(format!("mcp.servers.{name}"), path.to_owned());

        match self.servers.iter_mut().find(|(known, _)| known == name) {
            Some((_, known)) => known.clone_from(server),
            None => self.servers.push((name.to_owned(), server.clone())),
        }
    }
}

struct Reader {
    scope: Scope,
    draft: Draft,
}

impl Reader {
    /// Reads each file, and names what nothing here takes.
    fn configuration(&mut self, files: &[Existing]) -> Merged {
        let mut merged = Merged::default();

        for path in places::configs(self.scope) {
            let Some(file) = files.iter().find(|file| file.path == path) else {
                continue;
            };

            let mut empty = Vec::new();

            let all = match json::read(&file.text, TITLE, &mut empty) {
                Ok(all) => all,

                Err(why) => {
                    self.draft.leave(&path, &why);
                    continue;
                }
            };

            for key in empty {
                let why = if key == rules::KEY {
                    "it says what can run, and it has a `null`, so none of its rules is in the setup"
                } else {
                    "it has a `null`, which says nothing"
                };

                self.draft.leave(&format!("{path}, `{key}`"), why);
            }

            self.draft.leave_all(&path, quoted(settings::unknown(&all)));

            for (key, value) in entries(&all) {
                if key == settings::SERVERS {
                    self.servers_in(&path, value, &mut merged);
                } else {
                    merged.set(&path, key, value);
                }
            }
        }

        merged
    }

    fn servers_in(&mut self, path: &str, all: &Value, merged: &mut Merged) {
        for (name, value) in entries(all) {
            let what = format!("{path}, `mcp.{name}`");

            match (name.as_str(), value) {
                ("servers", Value::Map(servers)) => {
                    for (name, server) in servers {
                        merged.add_server(path, name, server);
                    }
                }

                ("servers", _) => self.draft.leave(&what, "it has no names of servers"),
                ("timeout", _) => self.draft.leave(&what, servers::NOTHING),

                _ => self.draft.leave(
                    &what,
                    "it is in the form of OpenCode 1. Move it to `mcp.servers` first",
                ),
            }
        }
    }

    /// The instructions of the setup, and those that have a setup of their own.
    fn instructions(
        &mut self,
        files: &[Existing],
        merged: &Merged,
    ) -> (Option<String>, Vec<Block>) {
        let found = merged.settings.iter().find(|(key, _)| key == instructions::KEY);

        let what = format!("{}, `{}`", merged.from(instructions::KEY), instructions::KEY);

        let named = match found.map(|(_, value)| texts(value)) {
            Some(Some(named)) => named,

            Some(None) => {
                self.draft.leave(&what, "it is no list of texts");
                Vec::new()
            }

            None => Vec::new(),
        };

        for one in &named {
            let why = if !instructions::is_own(self.scope, one) {
                "it is a file or an address somewhere else. Put its text into the `instructions` of the setup"
            } else if !instructions::has_file(self.scope, one, files) {
                "there is no such file"
            } else {
                continue;
            };

            self.draft.leave(&format!("{what}, `{one}`"), why);
        }

        let mut main = Vec::new();
        let mut others = Vec::new();

        let shared = places::shared_instructions(self.scope);

        if let Some(file) = files.iter().find(|file| file.path == shared) {
            main.extend(instructions::read(&file.text));
        }

        for file in files {
            let Some(setup) = instructions::setup_of(self.scope, file, &named) else {
                continue;
            };

            let setup = match setup {
                Ok(setup) => setup,

                Err(why) => {
                    self.draft.leave(&file.path, why);
                    continue;
                }
            };

            let Some(body) = instructions::read(&file.text) else {
                continue;
            };

            // This is the file that an applied setup of this name has.
            if setup.eq_ignore_ascii_case(name(self.scope)) {
                main.push(body);
            } else {
                let setup = block("setup", setup, vec![field("instructions", text(body))]);

                others.extend(self.draft.take(&file.path, setup));
            }
        }

        ((!main.is_empty()).then(|| main.join("\n\n")), others)
    }

    fn servers(&mut self, merged: &Merged) -> Vec<Block> {
        let mut found = Vec::new();

        for (name, server) in &merged.servers {
            let key = format!("mcp.servers.{name}");
            let what = format!("{}, `{key}`", merged.from(&key));

            if found.len() >= MOST_SERVERS {
                self.draft.leave(&what, "there are too many of them");
                continue;
            }

            let mut left = Vec::new();

            match servers::read(self.scope, name, server, &mut left) {
                Ok(server) => {
                    if let Some(server) = self.draft.take(&what, server) {
                        self.draft.leave_all(&what, quoted(left));
                        found.push(server);
                    }
                }

                Err(why) => self.draft.leave(&what, &why),
            }
        }

        found
    }

    /// The fields of the setup, and the rules that all agents have.
    fn settings(&mut self, merged: &Merged) -> (Vec<Field>, Vec<Rule>) {
        let all = Value::Map(merged.settings.clone());

        let mut left = Vec::new();
        let (mut fields, mut own) = settings::read(self.scope, &all, &mut left);
        let mut rules = Vec::new();

        if let Some(value) = get(&all, rules::KEY) {
            let known = rules::of_values(value).filter(|_| config::look_at(value).is_ok());

            if let Some(known) = known {
                let (shared, others) = rules::read(&known);

                fields.extend(shared);
                own.splice(0..0, others);
                rules = known;
            } else {
                left.push((
                    rules::KEY.to_owned(),
                    "it says what can run, and one of its rules cannot be in a setup, so none of them is there".to_owned(),
                ));
            }
        }

        for (key, why) in left {
            let path = merged.from(&key).to_owned();

            self.draft.leave(&format!("{path}, `{key}`"), &why);
        }

        fields.extend(part(NAME, own));

        // Each field by itself, so that one that breaks a rule does not take the others along.
        let mut found = Vec::new();

        for one in fields {
            let alone =
                Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

            match description().mistakes_in_export(&alone).first() {
                Some(mistake) => {
                    let path = places::config(self.scope);

                    self.draft.leave(&format!("{path}, `{}`", one.name), mistake);
                }

                None => found.push(one),
            }
        }

        (found, rules)
    }

    fn skills(&mut self, files: &[Existing]) -> Vec<Block> {
        let place = places::skills(self.scope);

        let mut folders: BTreeMap<&str, BTreeMap<&str, &Existing>> = BTreeMap::new();

        for file in files {
            let Some(path) = file.path.strip_prefix(&place) else {
                continue;
            };

            match path.split_once('/') {
                Some((name, inner)) => {
                    folders.entry(name).or_default().insert(inner, file);
                }

                None => self.draft.leave(&file.path, "a skill of a setup has a folder of its own"),
            }
        }

        let mut found = Vec::new();

        for (name, files) in folders {
            let what = format!("{place}{name}/");

            if name.starts_with('.') || name == "node_modules" {
                self.draft.leave(&what, "OpenCode does not look into this folder");
                continue;
            }

            let mut left = Vec::new();

            match skills::read(self.scope, name, &files, &mut left) {
                Ok(skill) => {
                    if let Some(skill) = self.draft.take(&what, skill) {
                        for (part, why) in left {
                            self.draft.leave(&format!("{what}{part}"), &why);
                        }

                        found.push(skill);
                    }
                }

                Err(why) => self.draft.leave(&what, &why),
            }
        }

        found
    }

    fn agents(
        &mut self,
        files: &[Existing],
        rules: &[Rule],
        known: (&[Block], &[Block]),
    ) -> Vec<Block> {
        let place = places::agents(self.scope);
        let mut found = Vec::new();

        for file in files {
            let Some(name) = file.path.strip_prefix(&place) else {
                continue;
            };

            let Some(stem) = name.strip_suffix(".md") else {
                self.draft.leave(&file.path, "it is no Markdown, so it is no agent");
                continue;
            };

            let mut left = Vec::new();

            match agents::read(self.scope, (stem, &file.text), rules, known, &mut left) {
                Ok(agent) => {
                    if let Some(agent) = self.draft.take(&file.path, agent) {
                        self.draft.leave_all(&file.path, quoted(left));
                        found.push(agent);
                    }
                }

                Err(why) => self.draft.leave(&file.path, &why),
            }
        }

        found
    }

    /// Names what is there and what no setup can hold.
    fn others(&mut self, files: &[Existing]) {
        for file in files {
            if let Some(why) = places::stays(self.scope, &file.path) {
                self.draft.leave(&file.path, why);
            }
        }
    }
}

/// Keys as they stand in a line for people.
fn quoted(left: Vec<(String, String)>) -> Vec<(String, String)> {
    left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect()
}
