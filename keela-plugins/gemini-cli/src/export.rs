//! Turns the files of Gemini CLI into blocks.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::skills::NO_FIELD;
use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Draft, Existing, Export, Field, Scope, Value, json, section, toml};

use crate::describe::{NAME, TITLE, description};
use crate::places::{self, AGENTS, POLICIES, SETTINGS, SKILLS};
use crate::{agents, hooks, instructions, rules, servers, settings, skills};

/// More servers, and more hooks, than anybody has in one file. Keela refuses an export with thousands of parts, and
/// then nothing at all would come out of it.
const MOST_BLOCKS: usize = 100;

const TOO_MANY: &str = "there are too many of them in this file";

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

    let found = reader.settings(files);
    let instructions = reader.instructions(files, found.is_hiding_instructions);
    let skills = reader.skills(files);
    let (permissions, tools) = reader.rules(files, found.has_limits);

    let listed = |name: &str, blocks: Vec<Block>| {
        let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    let fields: Vec<_> = instructions
        .map(|instructions| field("instructions", text(instructions)))
        .into_iter()
        .chain(found.model)
        .chain(listed("skills", skills))
        .chain(listed("mcp", found.servers))
        .chain(listed("hooks", found.hooks))
        .chain(permissions)
        .chain(part(NAME, [found.options, tools].concat()))
        .collect();

    let main = (!fields.is_empty()).then(|| block("setup", name(scope), fields));
    let main = main.and_then(|setup| reader.draft.take(SETTINGS, setup));

    let mut blocks: Vec<_> = main.into_iter().collect();

    blocks.extend(reader.agents(files));
    reader.others(files);

    Export { blocks, left: reader.draft.into_left() }
}

/// What the settings have for a setup.
#[derive(Default)]
struct Found {
    model: Option<Field>,
    servers: Vec<Block>,
    hooks: Vec<Block>,
    options: Vec<Field>,
    /// Whether the files with instructions have other names here.
    is_hiding_instructions: bool,
    /// Whether they hold back tools, which no setup can say.
    has_limits: bool,
}

struct Reader {
    scope: Scope,
    draft: Draft,
}

impl Reader {
    fn instructions(&mut self, files: &[Existing], is_hidden: bool) -> Option<String> {
        let path = places::instructions(self.scope);
        let text = section::read(&files.iter().find(|file| file.path == path)?.text)?;

        if is_hidden {
            self.draft.leave(
                path,
                "`context.fileName` in the settings leaves it out, so Gemini CLI does not read it",
            );

            return None;
        }

        if let Err(why) = instructions::check_imports(&text) {
            self.draft.leave(path, &why);

            return None;
        }

        if instructions::has_import(&text) {
            self.draft.leave(
                &format!("{path}, `@`"),
                "it takes in other files, which do not come with it",
            );
        }

        Some(text)
    }

    fn settings(&mut self, files: &[Existing]) -> Found {
        let Some(file) = files.iter().find(|file| file.path == SETTINGS) else {
            return Found::default();
        };

        let mut empty = Vec::new();

        let all = match json::read(&file.text, TITLE, &mut empty) {
            Ok(all) => all,

            Err(why) => {
                self.draft.leave(SETTINGS, &why);

                return Found::default();
            }
        };

        for key in empty {
            self.draft
                .leave(&format!("{SETTINGS}, `{key}`"), "it has a `null`, which says nothing");
        }

        let servers =
            get(&all, "mcpServers").map(|servers| self.servers(servers)).unwrap_or_default();

        let hooks = get(&all, "hooks").map(|hooks| self.hooks(hooks)).unwrap_or_default();

        let mut left = Vec::new();
        let (model, found) = settings::read(self.scope, &all, &mut left);

        self.draft.leave_all(SETTINGS, quoted(left));

        let model = model.filter(|model| self.is_fine("model.name", model));

        // Each by itself, so that one that breaks a rule does not take the others along.
        let options = found.into_iter().filter(|one| {
            let own = part(NAME, vec![one.clone()]);

            own.is_some_and(|own| self.is_fine(&one.name, &own))
        });

        let is_hiding_instructions = settings::context_files(&all)
            .is_some_and(|files| !files.iter().any(|file| file == instructions::FILE));

        Found {
            model,
            servers,
            hooks,
            options: options.collect(),
            is_hiding_instructions,
            has_limits: settings::has_limits(&all),
        }
    }

    /// Whether Keela takes a field in a setup.
    fn is_fine(&mut self, what: &str, one: &Field) -> bool {
        let alone =
            Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

        match description().mistakes_in_export(&alone).first() {
            Some(mistake) => {
                self.draft.leave(&format!("{SETTINGS}, `{what}`"), mistake);
                false
            }

            None => true,
        }
    }

    fn servers(&mut self, servers: &Value) -> Vec<Block> {
        let mut found = Vec::new();

        if !matches!(servers, Value::Map(_)) {
            self.draft.leave(&format!("{SETTINGS}, `mcpServers`"), "it has no names of servers");
        }

        for (name, server) in entries(servers) {
            let what = format!("{SETTINGS}, `mcpServers.{name}`");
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

    fn hooks(&mut self, hooks: &Value) -> Vec<Block> {
        let mut left = Vec::new();
        let mut found = hooks::read(self.scope, hooks, &mut left);

        for hook in found.drain(MOST_BLOCKS.min(found.len())..) {
            left.push((hook.name, TOO_MANY.to_owned()));
        }

        let left = left.into_iter().map(|(what, why)| (format!("`hooks`, {what}"), why)).collect();

        self.draft.leave_all(SETTINGS, left);
        self.draft.named("", found, SETTINGS)
    }

    /// The rules of all files, as permissions and as options.
    fn rules(&mut self, files: &[Existing], has_limits: bool) -> (Vec<Field>, Vec<Field>) {
        if self.scope == Scope::Project {
            return (Vec::new(), Vec::new());
        }

        let mut found = Vec::new();
        let mut is_losing_limit = has_limits;

        for file in files.iter().filter(|file| file.path.starts_with(POLICIES)) {
            // It looks for no others, and in no folder below.
            if !file.path.ends_with(".toml") || file.path[POLICIES.len()..].contains('/') {
                self.draft.leave(&file.path, "Gemini CLI does not read it as rules");
                continue;
            }

            let all = match toml::read(&file.text, TITLE) {
                Ok(all) => all,

                Err(why) => {
                    self.draft.leave(&file.path, &why);
                    is_losing_limit = true;
                    continue;
                }
            };

            for (key, value) in entries(&all) {
                let what = format!("{}, `{key}`", file.path);

                let Value::List(rules) = value else {
                    self.draft.leave(&what, "a setup has nothing for it");
                    continue;
                };

                // Another list is one of programs that look at each call, which is a limit, too.
                if key != rules::KEY {
                    self.draft.leave(&what, "a setup only has rules");
                    is_losing_limit = true;
                    continue;
                }

                if !rules.iter().all(rules::is_valid) {
                    self.draft.leave(&what, "one of them has a tool, a decision, a priority, or a mode that Gemini CLI does not take, so it reads none of the file");
                    is_losing_limit = true;
                    continue;
                }

                for (index, rule) in rules.iter().enumerate() {
                    match rules::read(rule) {
                        Ok(rule) => found.push(rule),

                        Err(why) => {
                            is_losing_limit |= rules::is_limit(rule);
                            self.draft.leave(&format!("{what}, number {}", index + 1), &why);
                        }
                    }
                }
            }
        }

        if is_losing_limit && !found.is_empty() {
            self.draft.leave(
                &format!("{POLICIES}, all rules"),
                "a setup cannot have one of the limits, and what is allowed would count without it",
            );

            return (Vec::new(), Vec::new());
        }

        if !rules::are_in_order(&found) {
            self.draft.leave(
                &format!("{POLICIES}, all rules"),
                "one that allows something has a higher priority than one that limits it, and a setup only has it the \
                 other way round",
            );

            return (Vec::new(), Vec::new());
        }

        rules::fields(&found)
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

                None => self.draft.leave(&file.path, "a skill of a setup has a folder of its own"),
            }
        }

        let mut found = Vec::new();

        for (name, files) in folders {
            let what = format!("{SKILLS}{name}/");

            if name.starts_with('.') {
                self.draft.leave(&what, "Gemini CLI does not look into a hidden folder");
                continue;
            }

            let mut left = Vec::new();

            match skills::read(name, &files, &mut left) {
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
            let name = &file.path[AGENTS.len()..];

            // See <https://github.com/google-gemini/gemini-cli/blob/v0.74.1/packages/core/src/agents/agentLoader.ts>.
            if !name.ends_with(".md") || name.starts_with('_') || name.contains('/') {
                self.draft.leave(&file.path, "Gemini CLI does not read it as an agent");
                continue;
            }

            let mut left = Vec::new();

            match agents::read(self.scope, &file.text, &mut left) {
                Ok(agent) => {
                    if let Some(agent) = self.draft.take(&file.path, agent) {
                        if name.strip_suffix(".md") != Some(agent.name.as_str()) {
                            left.push(("name".to_owned(), format!("a setup writes this agent to `{AGENTS}{}.md`. Move this file away before", agent.name)));
                        }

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
