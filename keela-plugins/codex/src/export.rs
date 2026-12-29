//! Turns the files of Codex into blocks.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::values::{block, entries, field, from_json, get, text};
use keela_target::{Block, Draft, Existing, Export, Field, Scope, Value, is_name, section, toml};

use crate::describe::{NAME, TITLE, description};
use crate::options::PROFILE;
use crate::places::{self, AGENTS, CONFIG, HOOKS, SKILLS};
use crate::{agents, hooks, instructions, servers, settings, skills};

/// More servers, and more hooks, than anybody has in one file. Keela refuses an export with thousands of parts, and
/// then nothing at all would come out of it.
const MOST_BLOCKS: usize = 100;

/// The reasons that only say that a setup has no field for something.
const PLAIN: [&str; 5] =
    [agents::NOTHING, servers::NOTHING, settings::NOTHING, skills::NOTHING, skills::NO_FIELD];

const TOO_MANY: &str = "there are too many of them in this file";

/// What a person has beside agents becomes one setup, which needs a name.
fn name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Home => "personal",
    }
}

pub fn export(scope: Scope, files: &[Existing]) -> Export {
    let mut reader = Reader { scope, draft: Draft::new(description(), &PLAIN) };

    let instructions = reader.instructions(files);
    let found = reader.configuration(files);
    let skills = reader.skills(files);

    let fields = Found { instructions, skills, ..found }.into_fields();
    let main = (!fields.is_empty()).then(|| block("setup", name(scope), fields));

    // It is there before the profiles are, so that none of them takes its name.
    let main = main.and_then(|setup| reader.draft.take(CONFIG, setup));

    let mut blocks: Vec<_> = main.into_iter().collect();

    blocks.extend(reader.profiles(files));
    blocks.extend(reader.agents(files));
    reader.others(files);

    Export { blocks, left: reader.draft.into_left() }
}

/// What becomes one setup.
#[derive(Default)]
struct Found {
    instructions: Option<String>,
    skills: Vec<Block>,
    servers: Vec<Block>,
    hooks: Vec<Block>,
    /// The model first, and then the options.
    settings: Vec<Field>,
}

impl Found {
    fn into_fields(self) -> Vec<Field> {
        let listed = |name: &str, blocks: Vec<Block>| {
            let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

            (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
        };

        let (model, options): (Vec<_>, Vec<_>) =
            self.settings.into_iter().partition(|field| field.name == "model");

        self.instructions
            .map(|instructions| field("instructions", text(instructions)))
            .into_iter()
            .chain(model)
            .chain(listed("skills", self.skills))
            .chain(listed("mcp", self.servers))
            .chain(listed("hooks", self.hooks))
            .chain(options)
            .collect()
    }
}

struct Reader {
    scope: Scope,
    draft: Draft,
}

impl Reader {
    fn instructions(&mut self, files: &[Existing]) -> Option<String> {
        let (chosen, other) = instructions::chosen(self.scope, files);

        if let Some((other, chosen)) = other.zip(chosen) {
            self.draft.leave(
                &other.path,
                &format!("Codex does not read it as long as `{}` is there", chosen.path),
            );
        }

        section::read(&chosen?.text)
    }

    /// The configuration of the project or the person, with the hooks that stand beside it.
    fn configuration(&mut self, files: &[Existing]) -> Found {
        let mut found = match files.iter().find(|file| file.path == CONFIG) {
            Some(file) => self.config(file, None).unwrap_or_default(),
            None => Found::default(),
        };

        if let Some(file) = files.iter().find(|file| file.path == HOOKS) {
            let json: Option<serde_json::Value> = serde_json::from_str(&file.text).ok();

            match json.as_ref().and_then(from_json) {
                Some(all) => match get(&all, "hooks") {
                    Some(all) => found.hooks.extend(self.hooks(HOOKS, "", all)),
                    None => self.draft.leave(HOOKS, "it has no `hooks`"),
                },

                None => self.draft.leave(HOOKS, "it is no JSON, so Codex cannot read it either"),
            }
        }

        found
    }

    /// Each profile is a setup of its own. See
    /// <https://learn.chatgpt.com/docs/config-file/config-advanced#profiles>.
    fn profiles(&mut self, files: &[Existing]) -> Vec<Block> {
        let mut blocks = Vec::new();

        for file in files {
            let Some(name) = places::profile_in(&file.path) else {
                continue;
            };

            if !is_name(name) {
                self.draft.leave(&file.path, "no setup can have the name of this profile");
                continue;
            }

            let Some(found) = self.config(file, Some(name)) else {
                continue;
            };

            let fields = found.into_fields();

            // The name of the profile is always there.
            let is_name = |field: &Field| {
                let own = field.value.as_block().filter(|_| field.name == NAME);

                own.is_some_and(|own| own.fields.iter().all(|own| own.name == PROFILE.name))
            };

            if fields.iter().all(is_name) {
                self.draft.leave(&file.path, "nothing in it is for a setup");
            } else {
                blocks.extend(self.draft.take(&file.path, block("setup", name, fields)));
            }
        }

        blocks
    }

    /// What is in one file of settings. Nothing comes back when nobody can read it.
    fn config(&mut self, file: &Existing, profile: Option<&str>) -> Option<Found> {
        let path = &file.path;

        let all = match toml::read(&file.text, TITLE) {
            Ok(all) => all,

            Err(why) => {
                self.draft.leave(path, &why);

                return None;
            }
        };

        let mut found = Found::default();

        if let (Some(_), Some(text)) = (profile, get(&all, "developer_instructions")) {
            match text.as_text() {
                Some(text) => found.instructions = Some(text.to_owned()),

                None => {
                    self.draft.leave(&format!("{path}, `developer_instructions`"), "it is no text");
                }
            }
        }

        if let Some(servers) = get(&all, "mcp_servers") {
            found.servers = self.servers(path, servers);
        }

        if let Some(hooks) = get(&all, "hooks") {
            let prefix = profile.map(|name| format!("{name}_")).unwrap_or_default();

            found.hooks = self.hooks(path, &prefix, hooks);
        }

        let mut left = Vec::new();
        let fields = settings::read(self.scope, profile, &all, &mut left);

        self.draft.leave_all(path, quoted(left));

        // Each field by itself, so that one that breaks a rule does not take the others along.
        for one in fields {
            let alone =
                Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

            match description().mistakes_in_export(&alone).first() {
                Some(mistake) => self.draft.leave(&format!("{path}, `{}`", one.name), mistake),
                None => found.settings.push(one),
            }
        }

        Some(found)
    }

    fn servers(&mut self, path: &str, servers: &Value) -> Vec<Block> {
        let mut found = Vec::new();

        if !matches!(servers, Value::Map(_)) {
            self.draft.leave(&format!("{path}, `mcp_servers`"), "it has no names of servers");
        }

        for (name, server) in entries(servers) {
            let what = format!("{path}, `mcp_servers.{name}`");
            let mut left = Vec::new();

            if found.len() >= MOST_BLOCKS {
                self.draft.leave(&what, TOO_MANY);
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

    fn hooks(&mut self, path: &str, prefix: &str, hooks: &Value) -> Vec<Block> {
        let mut left = Vec::new();
        let mut found = hooks::read(self.scope, hooks, &mut left);

        for hook in found.drain(MOST_BLOCKS.min(found.len())..) {
            left.push((hook.name, TOO_MANY.to_owned()));
        }

        let left = left.into_iter().map(|(what, why)| (format!("`hooks`, {what}"), why)).collect();

        self.draft.leave_all(path, left);
        self.draft.named(prefix, found, path)
    }

    fn skills(&mut self, files: &[Existing]) -> Vec<Block> {
        let mut folders: BTreeMap<&str, BTreeMap<&str, &Existing>> = BTreeMap::new();

        for file in files {
            let Some(path) = file.path.strip_prefix(SKILLS) else {
                continue;
            };

            match path.split_once('/') {
                Some((name, inner)) => {
                    folders.entry(name).or_default().insert(inner, file);
                }

                None => self.draft.leave(&file.path, "a skill has a folder of its own"),
            }
        }

        let mut found = Vec::new();

        for (name, files) in folders {
            let what = format!("{SKILLS}{name}/");

            // Codex goes past hidden folders.
            if name.starts_with('.') {
                self.draft.leave(&what, "Codex does not look into a hidden folder");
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

    fn agents(&mut self, files: &[Existing]) -> Vec<Block> {
        let mut found = Vec::new();

        for file in files.iter().filter(|file| file.path.starts_with(AGENTS)) {
            if !file.path.ends_with(".toml") {
                self.draft.leave(&file.path, "it is no TOML, so it is no agent");
                continue;
            }

            let mut left = Vec::new();

            match agents::read(self.scope, &file.text, &mut left) {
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
        let left: BTreeSet<_> = files.iter().filter_map(|file| places::stays(&file.path)).collect();

        for (what, why) in left {
            self.draft.leave(what, why);
        }
    }
}

/// Keys as they stand in a line for people.
fn quoted(left: Vec<(String, String)>) -> Vec<(String, String)> {
    left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect()
}
