//! Turns the files of Claude Code into blocks.

use std::collections::{BTreeMap, HashSet};

use keela_target::{Block, Existing, Export, Field, Left, Scope, Value, is_name};

use crate::describe::{NAME, description};

use crate::places::{
    self, AGENTS, INNER_INSTRUCTIONS, INSTRUCTIONS, LOCAL_SETTINGS, RULES, SETTINGS, SKILLS,
    servers,
};

use crate::skills::RESERVED;
use crate::values::{block, entries, field, from_json, get, json, reason, shown, text};
use crate::{agents, frontmatter, hooks, servers, settings, skills};

/// What a person has beside agents becomes one setup, which needs a name.
fn name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Home => "personal",
    }
}

pub fn export(scope: Scope, files: &[Existing]) -> Export {
    let mut reader = Reader { scope, left: Vec::new(), names: HashSet::new() };

    // An agent can name a server, so the servers come first.
    let servers = reader.servers(files);
    let (instructions, mut blocks) = reader.instructions(files);
    let settings = reader.settings(files);
    let skills = reader.skills(files);

    let mut fields = Vec::new();

    fields.extend(instructions.map(|instructions| field("instructions", text(instructions))));

    let (before, after): (Vec<_>, Vec<_>) =
        settings.into_iter().partition(|field| field.name == "model");

    let listed = |name: &str, blocks: Vec<Block>| {
        let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    fields.extend(before);
    fields.extend(listed("skills", skills));
    fields.extend(listed("mcp", servers.clone()));
    fields.extend(after);

    if !fields.is_empty() {
        blocks.insert(0, block("setup", name(scope), fields));
    }

    blocks.extend(reader.agents(files, &servers));
    reader.others(files);

    Export { blocks, left: reader.left }
}

struct Reader {
    scope: Scope,
    left: Vec<Left>,
    /// The kind and the name of each block, in small letters, because two with one name break an export.
    names: HashSet<(String, String)>,
}

impl Reader {
    fn leave(&mut self, what: &str, why: &str) {
        self.left.push(Left { what: shown(what), why: reason(why) });
    }

    /// Notes what one file has beside its block.
    fn leave_all(&mut self, path: &str, parts: Vec<(String, String)>) {
        for (part, why) in parts {
            self.leave(&format!("{path}, {part}"), &why);
        }
    }

    /// Takes a block when Keela does, because one mistake would refuse all of them.
    fn take(&mut self, what: &str, block: Block) -> Option<Block> {
        let key = (block.kind.clone(), block.name.to_ascii_lowercase());

        let alone = Export { blocks: vec![block], left: Vec::new() };
        let mistakes = description().mistakes_in_export(&alone);

        if let Some(mistake) = mistakes.first() {
            self.leave(what, mistake);

            return None;
        }

        if !self.names.insert(key) {
            self.leave(what, "there is another one with this name");

            return None;
        }

        alone.blocks.into_iter().next()
    }

    /// Gives hooks a name that no other one has, because they have none there.
    fn named(&mut self, prefix: &str, hooks: Vec<Block>, what: &str) -> Vec<Block> {
        let mut found = Vec::new();

        for mut hook in hooks {
            // A name can be 64 letters long, and this leaves room for the event and its number.
            let prefix: String = prefix.chars().take(40).collect();
            let wanted = format!("{prefix}{}", hook.name);

            let others = (2..).map(|number| format!("{wanted}_{number}"));

            let is_free = |name: &String| {
                !self.names.contains(&("hook".to_owned(), name.to_ascii_lowercase()))
            };

            hook.name = std::iter::once(wanted.clone())
                .chain(others)
                .find(is_free)
                .expect("there is always another number");

            found.extend(self.take(&format!("{what}, `hooks`"), hook));
        }

        found
    }

    fn servers(&mut self, files: &[Existing]) -> Vec<Block> {
        let path = servers(self.scope);

        let Some(file) = files.iter().find(|file| file.path == path) else {
            return Vec::new();
        };

        let all = match json(&file.text) {
            Ok(all) => all,

            Err(why) => {
                self.leave(path, &why);

                return Vec::new();
            }
        };

        let is_other = |projects: &serde_json::Value| {
            let has_servers = |one: &serde_json::Value| {
                one.get("mcpServers")
                    .and_then(|all| all.as_object())
                    .is_some_and(|all| !all.is_empty())
            };

            projects.as_object().is_some_and(|all| all.values().any(has_servers))
        };

        // The rest of this file is what Claude Code remembers for itself, and is no part of a setup.
        if self.scope == Scope::Home && all.get("projects").is_some_and(is_other) {
            self.leave(
                &format!("{path}, `projects`"),
                "it has servers that are only for one project on this computer",
            );
        }

        let mut found = Vec::new();

        let Some(servers) = all.get("mcpServers") else {
            return found;
        };

        let Some(servers) = servers.as_object() else {
            self.leave(&format!("{path}, `mcpServers`"), "it has no names of servers");

            return found;
        };

        for (name, server) in servers {
            let what = format!("{path}, `{name}`");
            let mut left = Vec::new();

            match servers::read(name, server, &mut left) {
                Ok(server) => {
                    if let Some(server) = self.take(&what, server) {
                        self.leave_all(
                            &what,
                            left.into_iter().map(|(a, b)| (format!("`{a}`"), b)).collect(),
                        );

                        found.push(server);
                    }
                }

                Err(why) => self.leave(&what, &why),
            }
        }

        found
    }

    /// The instructions of the setup, and those that have a file of their own.
    fn instructions(&mut self, files: &[Existing]) -> (Option<String>, Vec<Block>) {
        let mut main = Vec::new();
        let mut blocks = Vec::new();

        for file in files {
            let is_main = file.path == INNER_INSTRUCTIONS
                || self.scope == Scope::Project && file.path == INSTRUCTIONS;

            if is_main {
                main.extend(self.instruction(file, &file.text));
                continue;
            }

            let Some(rule) = file.path.strip_prefix(RULES) else {
                continue;
            };

            let Some(stem) = rule.strip_suffix(".md").filter(|stem| is_name(stem)) else {
                self.leave(&file.path, "only rules directly in this folder are read, with a plain name that ends in `.md`");
                continue;
            };

            let document = match frontmatter::read(&file.text) {
                Ok(document) => document,

                Err(why) => {
                    self.leave(&file.path, &why);
                    continue;
                }
            };

            // Only this one says when a rule counts. See
            // <https://code.claude.com/docs/en/memory#path-specific-rules>.
            if document.fields.iter().any(|(key, _)| key == "paths") {
                self.leave(
                    &file.path,
                    "it is only for some files, and the instructions of a setup are for all",
                );

                continue;
            }

            for (key, _) in &document.fields {
                self.leave(
                    &format!("{}, `{key}`", file.path),
                    "a setup has nothing for this field of a rule",
                );
            }

            let body = document.body;

            let Some(body) = self.instruction(file, &body) else {
                continue;
            };

            // This is the file that an applied setup of this name has.
            if stem.eq_ignore_ascii_case(name(self.scope)) {
                main.push(body);
            } else {
                blocks.extend(self.take(
                    &file.path,
                    block("setup", stem, vec![field("instructions", text(body))]),
                ));
            }
        }

        ((!main.is_empty()).then(|| main.join("\n\n")), blocks)
    }

    fn instruction(&mut self, file: &Existing, text: &str) -> Option<String> {
        let is_import = |word: &str| {
            word.strip_prefix('@').is_some_and(|path| path.contains('/') || path.ends_with(".md"))
        };

        if text.split_whitespace().any(is_import) {
            self.leave(
                &format!("{}, `@`", file.path),
                "it takes in other files, which do not come with it, and are looked for from another folder then",
            );
        }

        let text = text.trim_matches('\n');

        (!text.is_empty()).then(|| text.to_owned())
    }

    /// The settings in one file, without what says nothing.
    fn settings_in(&mut self, files: &[Existing], path: &str) -> Value {
        let Some(file) = files.iter().find(|file| file.path == path) else {
            return Value::Map(Vec::new());
        };

        let mut all = match json(&file.text) {
            Ok(all) => all,

            Err(why) => {
                self.leave(path, &why);

                return Value::Map(Vec::new());
            }
        };

        // A `null` must not keep the rest from being read.
        let unset: Vec<_> = all
            .iter()
            .filter(|(_, value)| from_json(value).is_none())
            .map(|(key, _)| key.clone())
            .collect();

        for key in unset {
            self.leave(&format!("{path}, `{key}`"), "it has a `null`, which says nothing");
            all.remove(&key);
        }

        from_json(&serde_json::Value::Object(all)).expect("nothing in it is a `null`")
    }

    /// The settings of the project or the person. The variables of a person in a project are where a setup
    /// puts its secrets, so they count too, and Keela only takes their names.
    fn settings_of(&mut self, files: &[Existing]) -> Value {
        let settings = self.settings_in(files, SETTINGS);

        if self.scope == Scope::Home {
            return settings;
        }

        let local = self.settings_in(files, LOCAL_SETTINGS);

        for (key, _) in entries(&local).iter().filter(|(key, _)| key != "env") {
            self.leave(
                &format!("{LOCAL_SETTINGS}, `{key}`"),
                "it is only for this person on this computer",
            );
        }

        if get(&local, "env").is_some_and(|own| !matches!(own, Value::Map(_))) {
            self.leave(
                &format!("{LOCAL_SETTINGS}, `env`"),
                "it is not what Claude Code takes there",
            );
        }

        let Some(own) = get(&local, "env").map(entries).filter(|own| !own.is_empty()) else {
            return settings;
        };

        // The one of the person wins.
        let shared = get(&settings, "env").map(entries).unwrap_or_default();
        let is_kept = |(name, _): &&(String, Value)| own.iter().all(|(other, _)| other != name);
        let all = shared.iter().filter(is_kept).chain(own).cloned().collect();

        let others = entries(&settings).iter().filter(|(key, _)| key != "env").cloned();

        Value::Map(others.chain([("env".to_owned(), Value::Map(all))]).collect())
    }

    fn settings(&mut self, files: &[Existing]) -> Vec<Field> {
        let settings = self.settings_of(files);
        let mut left = Vec::new();

        let fields = settings::read(self.scope, &settings, &mut left);

        self.leave_all(
            SETTINGS,
            left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect(),
        );

        let mut skipped = Vec::new();
        let hooks = get(&settings, "hooks").map(|hooks| hooks::read(hooks, &mut skipped));

        self.leave_all(
            SETTINGS,
            skipped.into_iter().map(|(what, why)| (format!("`hooks`, {what}"), why)).collect(),
        );

        let hooks = self.named("", hooks.unwrap_or_default(), SETTINGS);
        let hooks: Vec<_> = hooks.into_iter().map(Value::Block).collect();

        // Each field by itself, so that one that breaks a rule does not take the others along.
        let mut found = Vec::new();

        if !hooks.is_empty() {
            found.push(field("hooks", Value::List(hooks)));
        }

        for one in fields {
            let alone =
                Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

            match description().mistakes_in_export(&alone).first() {
                Some(mistake) => self.leave(&format!("{SETTINGS}, `{}`", one.name), mistake),
                None => found.push(one),
            }
        }

        found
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

                None => self.leave(&file.path, "a skill has a folder of its own"),
            }
        }

        let mut found = Vec::new();

        for (name, files) in folders {
            let what = format!("{SKILLS}{name}/");

            if name.eq_ignore_ascii_case(RESERVED) {
                self.leave(
                    &what,
                    "they come from an account of claude.ai, which keeps them itself",
                );

                continue;
            }

            let mut left = Vec::new();

            match skills::read(name, &files, &mut left) {
                Ok(skill) => {
                    if let Some(skill) = self.take(&what, skill) {
                        for (part, why) in left {
                            self.leave(&format!("{what}{part}"), &why);
                        }

                        found.push(skill);
                    }
                }

                Err(why) => self.leave(&what, &why),
            }
        }

        found
    }

    fn agents(&mut self, files: &[Existing], servers: &[Block]) -> Vec<Block> {
        let mut found = Vec::new();

        for file in files.iter().filter(|file| file.path.starts_with(AGENTS)) {
            if !file.path.ends_with(".md") {
                self.leave(&file.path, "it is no Markdown, so it is no agent");
                continue;
            }

            let mut left = Vec::new();

            let (mut agent, hooks) = match agents::read(&file.text, servers, &mut left) {
                Ok(found) => found,

                Err(why) => {
                    self.leave(&file.path, &why);
                    continue;
                }
            };

            let hooks = self.named(&format!("{}_", agent.name), hooks, &file.path);

            if !hooks.is_empty() {
                // What only this target knows comes last.
                let end = agent.fields.iter().position(|field| field.name == NAME);
                let hooks = Value::List(hooks.into_iter().map(Value::Block).collect());

                agent.fields.insert(end.unwrap_or(agent.fields.len()), field("hooks", hooks));
            }

            if let Some(agent) = self.take(&file.path, agent) {
                self.leave_all(&file.path, left);
                found.push(agent);
            }
        }

        found
    }

    /// Names what is there and what no setup can hold.
    fn others(&mut self, files: &[Existing]) {
        for file in files {
            if let Some(why) = places::stays(self.scope, &file.path) {
                self.leave(&file.path, why);
            }
        }
    }
}
