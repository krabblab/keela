//! Turns the files of Pi into blocks.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::skills::NO_FIELD;
use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Draft, Existing, Export, Field, Scope, Value, json, section};

use crate::describe::{NAME, TITLE, description};
use crate::{instructions, places, servers, settings, skills};

/// More servers than anybody has in one file. Keela refuses an export with thousands of parts, and then nothing at all
/// would come out of it.
const MOST_BLOCKS: usize = 100;

/// Why an entry with a `null` is left out.
const NULL: &str = "it has a `null`, which says nothing";

/// The reasons that only say that a setup has no field for something.
const PLAIN: [&str; 4] = [servers::NOTHING, settings::NOTHING, settings::KEPT, NO_FIELD];

/// What a person has becomes one setup, which needs a name.
fn name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Home => "personal",
    }
}

pub fn export(scope: Scope, files: &[Existing]) -> Export {
    let mut reader = Reader { scope, draft: Draft::new(description(), &PLAIN) };

    let (model, options) = reader.settings(files);
    let instructions = reader.instructions(files);
    let skills = reader.skills(files);
    let servers = reader.servers(files);

    let listed = |name: &str, blocks: Vec<Block>| {
        let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    let fields: Vec<_> = instructions
        .map(|instructions| field("instructions", text(instructions)))
        .into_iter()
        .chain(model)
        .chain(listed("skills", skills))
        .chain(listed("mcp", servers))
        .chain(part(NAME, options))
        .collect();

    let main = (!fields.is_empty()).then(|| block("setup", name(scope), fields));
    let main = main.and_then(|setup| reader.draft.take(&places::settings(scope), setup));

    reader.others(files);

    Export { blocks: main.into_iter().collect(), left: reader.draft.into_left() }
}

struct Reader {
    scope: Scope,
    draft: Draft,
}

impl Reader {
    fn instructions(&mut self, files: &[Existing]) -> Option<String> {
        let (chosen, others) = instructions::chosen(self.scope, files);
        let chosen = chosen?;

        for other in others {
            let why = format!("Pi reads `{}` instead", chosen.path);

            self.draft.leave(&other.path, &why);
        }

        section::read(&chosen.text)
    }

    /// The JSON of a file, and the names of what is `null` in it. Pi takes no comments in it, and reads nothing of a file that has one.
    fn json(&mut self, files: &[Existing], path: &str) -> Option<(Value, Vec<String>)> {
        let file = files.iter().find(|file| file.path == path)?;
        let plain = file.text.strip_prefix('\u{feff}').unwrap_or(&file.text);

        if let Err(error) = serde_json::from_str::<serde_json::Value>(plain) {
            let (line, column) = (error.line(), error.column());

            self.draft.leave(
                path,
                &format!("Pi cannot read it, because it is no JSON or has a comment: line {line}, column {column}"),
            );

            return None;
        }

        let mut empty = Vec::new();

        match json::read(plain, TITLE, &mut empty) {
            Ok(all) => Some((all, empty)),

            Err(why) => {
                self.draft.leave(path, &why);

                None
            }
        }
    }

    fn settings(&mut self, files: &[Existing]) -> (Option<Field>, Vec<Field>) {
        let path = places::settings(self.scope);

        let Some((all, empty)) = self.json(files, &path) else {
            return (None, Vec::new());
        };

        for key in empty {
            self.draft.leave(&format!("{path}, `{key}`"), NULL);
        }

        let mut left = Vec::new();
        let (model, own) = settings::read(self.scope, &all, &mut left);

        self.draft.leave_all(&path, quoted(left));

        // Each by itself, so that one that breaks a rule does not take the others along.
        let model = model.filter(|model| self.is_fine(&path, "defaultModel", model));

        let own = own.into_iter().filter(|one| {
            let alone = part(NAME, vec![one.clone()]);

            alone.is_some_and(|alone| self.is_fine(&path, &one.name, &alone))
        });

        (model, own.collect())
    }

    /// Whether Keela takes a field in a setup.
    fn is_fine(&mut self, path: &str, what: &str, one: &Field) -> bool {
        let alone =
            Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

        match description().mistakes_in_export(&alone).first() {
            Some(mistake) => {
                self.draft.leave(&format!("{path}, `{what}`"), mistake);
                false
            }

            None => true,
        }
    }

    fn servers(&mut self, files: &[Existing]) -> Vec<Block> {
        let path = places::servers(self.scope);

        let Some((all, empty)) = self.json(files, &path) else {
            return Vec::new();
        };

        let has_server = |key: &str| {
            let servers = get(&all, servers::KEY).map(entries).unwrap_or_default();

            servers.iter().any(|(name, _)| key.starts_with(&format!("{}.{name}.", servers::KEY)))
        };

        // Those inside of a server are named together with it.
        for key in empty.iter().filter(|key| !has_server(key)) {
            self.draft.leave(&format!("{path}, `{key}`"), NULL);
        }

        for (key, _) in entries(&all) {
            if !matches!(key.as_str(), "$schema" | servers::KEY) {
                self.draft.leave(&format!("{path}, `{key}`"), settings::NOTHING);
            }
        }

        let Some(servers) = get(&all, servers::KEY) else {
            return Vec::new();
        };

        if !matches!(servers, Value::Map(_)) {
            self.draft.leave(&format!("{path}, `{}`", servers::KEY), "it has no names of servers");
        }

        let mut found = Vec::new();

        for (name, server) in entries(servers) {
            let what = format!("{path}, `{}.{name}`", servers::KEY);
            let mut left = Vec::new();

            if found.len() >= MOST_BLOCKS {
                self.draft.leave(&what, "there are too many of them in this file");
                continue;
            }

            // Pi refuses the whole server for one, and without it, the server would be there.
            let inner = format!("{}.{name}.", servers::KEY);

            if let Some(key) = empty.iter().find_map(|key| key.strip_prefix(&inner)) {
                self.draft.leave(
                    &what,
                    &format!("its `{key}` has a `null`, and Pi leaves out such a server"),
                );

                continue;
            }

            // Pi only uses the first of them, and the order in the file is not known here.
            let same = entries(servers)
                .iter()
                .find(|(other, _)| other != name && servers::is_same(other, name));

            if let Some((other, _)) = same {
                let why = format!(
                    "Pi takes it and `{other}` for one server. Give one of them another name"
                );

                self.draft.leave(&what, &why);
                continue;
            }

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

                None if skills::IGNORES.contains(&path) => self.draft.leave(
                    &file.path,
                    "Pi skips the skills that it names, and the setup has them, too. Take out those that you do not want",
                ),

                None => self.draft.leave(&file.path, "a skill of a setup has a folder of its own"),
            }
        }

        let mut found = Vec::new();

        for (name, files) in folders {
            let what = format!("{place}{name}/");

            if name.starts_with('.') {
                self.draft.leave(&what, "Pi does not look into a hidden folder");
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

    /// Names what is there and what no setup can hold.
    fn others(&mut self, files: &[Existing]) {
        let left: BTreeSet<_> =
            files.iter().filter_map(|file| places::stays(self.scope, &file.path)).collect();

        for (what, why) in left {
            self.draft.leave(what, why);
        }
    }
}

/// Keys as they stand in a line for people.
fn quoted(left: Vec<(String, String)>) -> Vec<(String, String)> {
    left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect()
}
