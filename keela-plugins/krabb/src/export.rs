//! Turns the file for an import into blocks.

use std::collections::BTreeSet;

use keela_target::values::{block, entries, field, get, part, text, texts};
use keela_target::{Block, Draft, Existing, Export, Field, Scope, Value, is_name, toml};

use crate::describe::{NAME, TITLE, description};

use crate::options::{
    self, CHANNEL, CLIENT, CLIENTS, MAIN, OWNER, Own, PLACE, POWERS, ROLES, SECTION, SHARED,
    mistake,
};

use crate::settings::{self, NOTHING};
use crate::whole::{CHANNELS, IS_CHANNEL, MOST_AGENTS, is_role};
use crate::write::{VERSION, write};
use crate::{agents, places, plugins};

/// More channels, plugins, or agents than anybody has. Keela refuses an export with thousands of parts, and then
/// nothing at all would come out of it.
const MOST_BLOCKS: usize = 100;

const TOO_MANY: &str = "there are too many of them in this file";
const NO_TABLE: &str = "it is no table";

/// The tables with parts that become blocks of their own.
const TABLES: [&str; 3] = ["channels", "clients", "agents"];

/// What a person has beside agents becomes setups, and the one for all of Krabb needs a name.
fn name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Home => "personal",
    }
}

pub fn export(scope: Scope, files: &[Existing]) -> Export {
    let mut reader = Reader {
        scope,
        path: "",
        draft: Draft::new(description(), &[NOTHING]),
        lost: BTreeSet::new(),
    };

    let (chosen, other) = places::chosen(files);

    if let Some(other) = other {
        reader.draft.leave(
            &other.path,
            "a `Krabbfile` is there too, and this is only from that one. Krabb 0.1.4 imports this one unless \
             `--path` names the other",
        );
    }

    let mut blocks = Vec::new();

    if let Some(file) = chosen {
        reader.path = &file.path;

        match toml::read(&file.text, TITLE).and_then(outline) {
            Ok(file) => blocks = reader.file(&file),
            Err(why) => reader.draft.leave(&file.path, &why),
        }
    }

    Export { blocks, left: reader.draft.into_left() }
}

/// What every file for an import has. Krabb refuses one without a part of it.
struct File {
    config: Value,
    plugins: Vec<Value>,
    others: Vec<String>,
}

fn outline(all: Value) -> Result<File, String> {
    match get(&all, "version") {
        Some(Value::Text(version)) if version == VERSION => {}

        Some(_) => {
            return Err(format!(
                "its `version` is not {VERSION:?}, which is all that Krabb 0.1.4 reads"
            ));
        }

        None => return Err("it has no `version`, so Krabb refuses it".to_owned()),
    }

    let (Some(config @ Value::Map(_)), Some(Value::List(plugins))) =
        (get(&all, "config"), get(&all, "plugins"))
    else {
        return Err("Krabb refuses it without the table `config` and the list `plugins`".to_owned());
    };

    Ok(File {
        config: with_roles(config),
        plugins: plugins.clone(),
        others: settings::unknown(&all, &["version", "config", "plugins"]),
    })
}

/// The settings with a table for each role, which can also be only the name of a preset.
fn with_roles(settings: &Value) -> Value {
    let whole = |(role, value): &(String, Value)| {
        let value = match value {
            Value::Text(_) => Value::Map(vec![("preset".to_owned(), value.clone())]),
            value => value.clone(),
        };

        (role.clone(), value)
    };

    let entry = |(name, value): &(String, Value)| {
        let value = match value {
            Value::Map(roles) if name == "roles" => Value::Map(roles.iter().map(whole).collect()),
            value => value.clone(),
        };

        (name.clone(), value)
    };

    match settings {
        Value::Map(all) => Value::Map(all.iter().map(entry).collect()),
        value => value.clone(),
    }
}

/// A channel or a client.
struct Section {
    table: &'static str,
    id: String,
    found: Found,
}

/// The fields of a setup: the model, and the options.
#[derive(Clone, Default)]
struct Found {
    model: Option<Field>,
    own: Vec<Field>,
}

impl Found {
    fn is_empty(&self) -> bool {
        self.model.is_none() && self.own.is_empty()
    }

    fn has_role(&self) -> bool {
        self.own.iter().any(|own| is_role(&own.name))
    }

    fn into_setup(self, name: &str) -> Block {
        block("setup", name, self.model.into_iter().chain(part(NAME, self.own)).collect())
    }
}

struct Reader<'f> {
    scope: Scope,
    path: &'f str,
    draft: Draft,
    /// The channels and clients that stay behind.
    lost: BTreeSet<String>,
}

impl Reader<'_> {
    fn file(&mut self, file: &File) -> Vec<Block> {
        let config = &file.config;

        self.leave_all("", file.others.iter().map(|key| (key.clone(), NOTHING.to_owned())));

        let mut plugins = self.plugins(&file.plugins);
        let main = self.main(config);
        let mut sections = self.sections(config, "channels", "channel", &CHANNEL);

        sections.extend(self.sections(config, "clients", "client", &CLIENT));

        if self.scope == Scope::Project
            && (main.has_role() || sections.iter().any(|one| one.found.has_role()))
        {
            self.hold_back(&mut sections, &plugins);
        }

        let mut blocks = Vec::new();

        if !main.is_empty() {
            blocks.extend(self.take("config", main.into_setup(name(self.scope))));
        }

        for Section { table, id, found } in sections {
            let own = plugins.iter().position(|(plugin, _)| *plugin == id);
            let own = own.map(|place| plugins.remove(place).1).unwrap_or_default();

            let found = Found { own: found.own.into_iter().chain(own).collect(), ..found };

            blocks.extend(self.take(&format!("config.{table}.{id}"), found.into_setup(&id)));
        }

        for (id, own) in plugins {
            let what = format!("plugins, {id}");

            if self.lost.contains(&id) {
                self.leave(
                    &what,
                    "what it is for stays behind, and without those limits it could do more",
                );
            } else {
                blocks.extend(self.take(&what, Found { model: None, own }.into_setup(&id)));
            }
        }

        blocks.extend(self.agents(config));

        // Without one of these, Krabb goes by its rules from before it had them.
        if has_roles(config) && !blocks.iter().any(keeps_roles) {
            self.leave(
                "config",
                "no `preset` and no role comes along, and without any, Krabb does not hold the shell to a folder. \
                 Give the setup a `preset`",
            );
        }

        blocks
    }

    /// Says that commands are off, as a setup for a project does by itself once there is a preset. What says nothing
    /// else does not need a setup.
    fn hold_back(&self, sections: &mut Vec<Section>, plugins: &[(String, Vec<Field>)]) {
        let off = || field("shell", text("off"));

        sections.retain(|Section { id, found, .. }| {
            let is_known = CHANNELS.contains(&id.as_str()) || CLIENTS.contains(&id.as_str());
            let is_bare = found.model.is_none() && found.own.len() == 2 && found.own[1] == off();

            !(is_known && is_bare)
        });

        for section in &mut *sections {
            if !section.found.own.iter().any(|own| own.name == "shell") {
                section.found.own.push(off());
                section.found.own.sort_by_key(|own| place_of(&own.name));
            }
        }

        for (id, own) in plugins {
            let is_channel = own.iter().any(|own| {
                own.name == "plugin_capabilities"
                    && texts(&own.value).is_some_and(|all| all.iter().any(|one| one == IS_CHANNEL))
            });

            let is_there = self.lost.contains(id) || sections.iter().any(|one| one.id == *id);

            if is_channel && !is_there {
                let own = vec![field("channel", text(id)), off()];

                let found = Found { model: None, own };

                sections.push(Section { table: "channels", id: id.clone(), found });
            }
        }
    }

    fn main(&mut self, config: &Value) -> Found {
        let all = [&SHARED[..], &ROLES, &MAIN].concat();
        let mut left = Vec::new();

        let mut found =
            Found { model: None, own: options::read(self.scope, &all, config, &mut left) };

        match get(config, "model") {
            Some(model @ Value::Text(_)) => found.model = Some(field("model", model.clone())),
            Some(_) => left.push(("model".to_owned(), "it is no text".to_owned())),

            None => {}
        }

        found.model = found.model.filter(|model| is_right(model, &all, &mut left));
        found.own.retain(|own| is_right(own, &all, &mut left));

        for key in settings::unknown(config, &known(&all)) {
            if !TABLES.contains(&key.as_str()) {
                let why = settings::reason(&key).to_owned();

                left.push((key, why));
            } else if !matches!(get(config, &key), Some(Value::Map(_))) {
                left.push((key, NO_TABLE.to_owned()));
            }
        }

        self.leave_all("config.", left);

        // Each value is right, and Krabb can still refuse them together.
        match write(self.scope, &[found.clone().into_setup("a")]) {
            Ok(_) => found,

            Err(why) => {
                self.leave("config", &why.to_string());
                Found::default()
            }
        }
    }

    /// The channels or the clients. One that would do more than before stays behind as a whole.
    fn sections(
        &mut self,
        config: &Value,
        table: &'static str,
        option: &str,
        own: &[Own],
    ) -> Vec<Section> {
        // Whoever sits at a client is its owner.
        let roles = if table == "clients" { &OWNER[..] } else { &ROLES };

        let all = [&SHARED[..], &POWERS, roles, &SECTION, own].concat();
        let mut sections = Vec::new();

        for (id, section) in get(config, table).map(entries).unwrap_or_default() {
            let what = format!("config.{table}.{id}");

            let found = if sections.len() >= MOST_BLOCKS {
                Err(TOO_MANY.to_owned())
            } else if table == "clients" && !CLIENTS.contains(&id.as_str()) {
                Err("another agent comes in there, with a token that only this Krabb has. Make a new one with \
                     `krabb client token`"
                    .to_owned())
            } else {
                self.section(&what, section, &all, field(option, text(id)))
            };

            match found {
                Ok(found) => sections.push(Section { table, id: id.clone(), found }),

                Err(why) => {
                    self.leave(&what, &why);
                    self.lost.insert(id.clone());
                }
            }
        }

        sections
    }

    fn section(
        &mut self,
        what: &str,
        section: &Value,
        all: &[Own],
        place: Field,
    ) -> Result<Found, String> {
        if !matches!(section, Value::Map(_)) {
            return Err(NO_TABLE.to_owned());
        }

        let is_client = place.name == "client";
        let section = &with_roles(section);
        let mut left = Vec::new();
        let mut own = options::read(self.scope, all, section, &mut left);

        let model = get(section, "model").map(|model| field("model", model.clone()));

        if model.as_ref().is_some_and(|model| model.value.as_text().is_none()) {
            left.push(("model".to_owned(), "it is no text".to_owned()));
        }

        // Krabb writes an empty list where nobody is named, and it says nothing.
        own.retain(|own| !matches!(&own.value, Value::List(all) if all.is_empty()));

        own.iter().chain(&model).for_each(|one| {
            is_right(one, all, &mut left);
        });

        if let Some((key, why)) = left.first() {
            return Err(format!("it stays behind as a whole, because of its `{key}`: {why}"));
        }

        let (harmless, others): (Vec<_>, Vec<_>) = settings::unknown(section, &known(all))
            .into_iter()
            .partition(|key| settings::is_harmless(key, is_client));

        if let Some(key) = others.first() {
            return Err(format!(
                "it stays behind as a whole, because a setup has nothing for its `{key}`, which can hold it back"
            ));
        }

        let found = Found { model, own: std::iter::once(place).chain(own).collect() };

        // A channel for everybody, or one with a name that Krabb does not take.
        write(self.scope, &[found.clone().into_setup("a")]).map_err(|why| why.to_string())?;

        let harmless = harmless.into_iter().map(|key| {
            let why = settings::reason(&key).to_owned();

            (key, why)
        });

        self.leave_all(&format!("{what}."), harmless);

        Ok(found)
    }

    fn plugins(&mut self, plugins: &[Value]) -> Vec<(String, Vec<Field>)> {
        let mut found: Vec<(String, Vec<Field>)> = Vec::new();

        for (place, plugin) in plugins.iter().enumerate() {
            let read = plugins::read(plugin).and_then(|(id, own)| {
                let setup = Found { model: None, own: own.clone() }.into_setup("a");

                write(self.scope, &[setup]).map_err(|why| why.to_string())?;

                match found.iter().any(|(other, _)| *other == id) {
                    true => {
                        Err("there is another one with this ID, so Krabb refuses both".to_owned())
                    }

                    false if found.len() >= MOST_BLOCKS => Err(TOO_MANY.to_owned()),
                    false => Ok((id, own)),
                }
            });

            match read {
                Ok(plugin) => found.push(plugin),
                Err(why) => self.leave(&format!("plugins, number {}", place + 1), &why),
            }
        }

        found
    }

    fn agents(&mut self, config: &Value) -> Vec<Block> {
        let mut found = Vec::new();

        for (name, agent) in get(config, "agents").map(entries).unwrap_or_default() {
            let what = format!("config.agents.{name}");

            if found.len() >= MOST_AGENTS {
                self.leave(&what, TOO_MANY);
                continue;
            }

            match agents::read(self.scope, name, agent) {
                Ok(agent) => found.extend(self.take(&what, agent)),
                Err(why) => self.leave(&what, &why),
            }
        }

        found
    }

    fn take(&mut self, what: &str, block: Block) -> Option<Block> {
        if !is_name(&block.name) {
            self.leave(what, "no setup can have this name");

            return None;
        }

        self.draft.take(&format!("{}, `{what}`", self.path), block)
    }

    fn leave(&mut self, what: &str, why: &str) {
        self.draft.leave(&format!("{}, `{what}`", self.path), why);
    }

    fn leave_all(&mut self, around: &str, left: impl IntoIterator<Item = (String, String)>) {
        for (key, why) in left {
            self.leave(&format!("{around}{key}"), &why);
        }
    }
}

/// Whether Krabb takes the value, which is noted by its key when it does not.
fn is_right(one: &Field, all: &[Own], left: &mut Vec<(String, String)>) -> bool {
    let key = all.iter().find(|own| own.name == one.name).map_or("model", |own| own.key);
    let wrong = mistake(&one.name, &one.value);

    left.extend(wrong.clone().map(|why| (key.to_owned(), why)));
    wrong.is_none()
}

fn known(all: &[Own]) -> Vec<&'static str> {
    all.iter().map(|own| own.key).chain(["model"]).collect()
}

/// Whether presets and roles count, which one of them anywhere is enough for.
fn has_roles(config: &Value) -> bool {
    let has = |settings: &Value| {
        get(settings, "preset").is_some()
            || get(settings, "roles").is_some_and(|roles| !entries(roles).is_empty())
    };

    let inside = ["channels", "clients"]
        .iter()
        .flat_map(|table| get(config, table).map(entries).unwrap_or_default());

    has(config) || inside.into_iter().any(|(_, section)| has(section))
}

fn keeps_roles(block: &Block) -> bool {
    let own = block.field(NAME).and_then(|field| field.value.as_block());

    own.is_some_and(|own| own.fields.iter().any(|field| is_role(&field.name)))
}

/// Where an option stands among those of a channel or a client.
fn place_of(name: &str) -> Option<usize> {
    let all = [&PLACE[..], &SHARED, &POWERS, &ROLES, &SECTION, &CHANNEL, &CLIENT].concat();

    all.iter().position(|own| own.name == name)
}
