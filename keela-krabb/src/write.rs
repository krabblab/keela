//! Says which entries make a setup.
//!
//! All of them are in one file. Krabb takes it only with a version, a configuration, and a list of plugins, so
//! these are there also when a setup says nothing about them.

use std::collections::BTreeMap;

use keela_target::values::{option, text};
use keela_target::{Block, Format, Output, Outputs, Scope, Value};

use crate::describe::NAME;

use crate::options::{
    self, CHANNEL, CLIENT, CLIENTS, MAIN, Own, PLACE, ROLES, SECTION, SHARED, is_id, mistake,
};

use crate::places::KRABBFILE;
use crate::{agents, plugins};

/// The version of the file, which is not the one of Krabb.
pub const VERSION: &str = "0.1";

/// What makes a sender more than a stranger.
const NAMES: [&str; 3] = ["owner", "admin", "member"];

type Key = Vec<String>;

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String> {
    if blocks.is_empty() {
        return Ok(Vec::new());
    }

    let mut writer =
        Writer { scope, outputs: Outputs::default(), tables: Vec::new(), plugins: BTreeMap::new() };

    writer.entry(key(&["version"]), text(VERSION))?;

    for block in blocks {
        writer.block(block)?;
    }

    writer.finish()
}

struct Writer {
    scope: Scope,
    outputs: Outputs,
    /// The channels and clients that have to be there, also without a setting.
    tables: Vec<Key>,
    plugins: BTreeMap<String, Value>,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "agent" => {
                let agent = agents::write(self.scope, block)?;

                self.entry(key(&["config", "agents", &block.name]), agent)
            }

            other => Err(format!("Krabb has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
        let channel = channel(setup)?;
        let client = option(setup, NAME, "client").and_then(Value::as_text);

        if let Some(wrong) = misplaced(setup, channel, client).or_else(|| wrong(setup)) {
            return Err(wrong);
        }

        let mut shared: Vec<_> = setup
            .field("model")
            .map(|field| (key(&["model"]), field.value.clone()))
            .into_iter()
            .chain(options::write(self.scope, &SHARED, setup)?)
            .collect();

        shared.extend(options::write(self.scope, &ROLES, setup)?);

        let both = options::write(self.scope, &SECTION, setup)?;
        let main = key(&["config"]);

        if channel.is_none() && client.is_none() {
            self.settings(&main, &shared)?;
        }

        for (table, id, own) in
            [("channels", channel, &CHANNEL[..]), ("clients", client, &CLIENT[..])]
        {
            if let Some(id) = id {
                let place = key(&["config", table, id]);

                self.settings(&place, &shared)?;
                self.settings(&place, &both)?;
                self.settings(&place, &options::write(self.scope, own, setup)?)?;
                self.tables.push(place);
            }
        }

        self.settings(&main, &options::write(self.scope, &MAIN, setup)?)?;

        if let Some((id, plugin)) = plugins::write(self.scope, setup)? {
            if self.plugins.get(&id).is_some_and(|other| *other != plugin) {
                return Err(format!(
                    "the setup needs the plugin `{id}` in two different ways. Keep one of them"
                ));
            }

            self.plugins.insert(id, plugin);
        }

        setup.listed("agents").try_for_each(|agent| self.block(agent))
    }

    fn settings(&mut self, place: &[String], settings: &[(Key, Value)]) -> Result<(), String> {
        for (inner, value) in settings {
            self.entry([place, inner].concat(), value.clone())?;
        }

        Ok(())
    }

    fn entry(&mut self, key: Key, value: Value) -> Result<(), String> {
        let path = KRABBFILE.to_owned();

        self.outputs.add(Output::Entry { path, format: Format::Toml, key, value })
    }

    fn finish(mut self) -> Result<Vec<Output>, String> {
        let tables = std::mem::take(&mut self.tables);

        // The configuration comes last, because each of the others is inside of it.
        for table in tables.into_iter().chain([key(&["config"])]) {
            if !keys(self.outputs.as_slice()).any(|(key, _)| key.starts_with(&table)) {
                self.entry(table, Value::Map(Vec::new()))?;
            }
        }

        if self.plugins.is_empty() {
            self.entry(key(&["plugins"]), Value::List(Vec::new()))?;
        }

        for value in std::mem::take(&mut self.plugins).into_values() {
            self.outputs.add(Output::Item {
                path: KRABBFILE.to_owned(),
                format: Format::Toml,
                key: key(&["plugins"]),
                value,
            })?;
        }

        let all = self.outputs.into_vec();

        match open_channel(&all) {
            Some(open) => Err(open),
            None => Ok(all),
        }
    }
}

fn channel(setup: &Block) -> Result<Option<&str>, String> {
    let channel = option(setup, NAME, "channel").and_then(Value::as_text);

    match channel {
        Some(id) if CLIENTS.contains(&id) => Err(format!(
            "`{id}` is a client that comes with Krabb, and no channel. Write `client = {id:?}`"
        )),

        Some(id) if !is_id(id) => {
            Err(format!("{id:?} is no ID of a channel. Those have small letters, digits, and `-`"))
        }

        channel => Ok(channel),
    }
}

/// An option that says nothing without a channel or a client.
fn misplaced(setup: &Block, channel: Option<&str>, client: Option<&str>) -> Option<String> {
    let has = |all: &[Own]| {
        all.iter().map(|own| own.name).find(|name| option(setup, NAME, name).is_some())
    };

    let [of_channel, of_client] = PLACE.map(|own| own.name);

    let (name, how) = if let (None, Some(name)) = (channel, has(&CHANNEL)) {
        (name, format!("a channel. Say which one, as in `{of_channel} = \"telegram\"`"))
    } else if let (None, Some(name)) = (client, has(&CLIENT)) {
        (name, format!("a client. Say which one, as in `{of_client} = \"tui\"`"))
    } else if let (None, None, Some(name)) = (channel, client, has(&SECTION)) {
        (name, format!("a channel or a client. Say which one with `{of_channel}` or `{of_client}`"))
    } else {
        return None;
    };

    Some(format!("`{name}` of the setup `{}` is only for {how}", setup.name))
}

fn wrong(setup: &Block) -> Option<String> {
    let own = setup.field(NAME).and_then(|field| field.value.as_block());
    let own = own.map(|own| own.fields.as_slice()).unwrap_or_default();

    own.iter().chain(setup.field("model")).find_map(|field| mistake(&field.name, &field.value))
}

/// Everybody who finds a channel can write to it, and without a name in it, everybody is the same.
fn open_channel(all: &[Output]) -> Option<String> {
    let of_channel = |key: &[String], name: &str| match key {
        [_, table, id, inner] if table == "channels" && inner == name => Some(id.clone()),
        _ => None,
    };

    let names_somebody = |id: &str| {
        keys(all).any(|(key, value)| {
            NAMES.iter().any(|name| of_channel(key, name).as_deref() == Some(id))
                && match value {
                    Value::List(people) => !people.is_empty(),
                    value => value.as_text().is_some_and(|person| !person.trim().is_empty()),
                }
        })
    };

    keys(all).filter(|(_, value)| **value == Value::Bool(true)).find_map(|(key, _)| {
        let (id, name) = ["tools", "shell"]
            .into_iter()
            .find_map(|name| Some((of_channel(key, name)?, name)))?;

        (!names_somebody(&id)).then(|| {
            format!(
                "the channel `{id}` has `{name}` on and names nobody, so every stranger there could use it. Name \
                 people with `owner`, `admin`, or `member`"
            )
        })
    })
}

fn keys(all: &[Output]) -> impl Iterator<Item = (&Key, &Value)> {
    all.iter().filter_map(|output| match output {
        Output::Entry { key, value, .. } => Some((key, value)),
        _ => None,
    })
}

fn key(names: &[&str]) -> Key {
    names.iter().map(|name| (*name).to_owned()).collect()
}
