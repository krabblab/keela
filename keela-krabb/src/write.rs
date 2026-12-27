//! Says what makes a setup.
//!
//! Krabb takes the file only with a version, a configuration, and a list of plugins, and an import puts all of it in
//! the place of what was there. So each of the three is one entry, and nothing that somebody else wrote can hide
//! beside what a setup says: Keela says that it is in the way.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::values::{option, text};
use keela_target::{Block, Format, Output, Outputs, Scope, Value};

use crate::describe::NAME;

use crate::options::{
    self, CHANNEL, CLIENT, CLIENTS, MAIN, OWNER, Own, PLACE, POWERS, ROLES, SECTION, SHARED, is_id,
    mistake,
};

use crate::places::KRABBFILE;
use crate::whole::{Key, Settings, key};
use crate::{agents, plugins};

/// The version of the file, which is not the one of Krabb.
pub const VERSION: &str = "0.1";

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String> {
    if blocks.is_empty() {
        return Ok(Vec::new());
    }

    let mut writer = Writer {
        scope,
        outputs: Outputs::default(),
        tables: Vec::new(),
        off: BTreeSet::new(),
        plugins: BTreeMap::new(),
    };

    for block in blocks {
        writer.block(block)?;
    }

    writer.finish()
}

struct Writer {
    scope: Scope,
    /// Each setting for itself, because two setups can want different ones.
    outputs: Outputs,
    /// The channels and clients that have to be there, also without a setting.
    tables: Vec<Key>,
    /// What a setup turns off for all of Krabb.
    off: BTreeSet<&'static str>,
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

        let is_everywhere = channel.is_none() && client.is_none();

        let powers = options::write(self.scope, &POWERS, setup)?;

        shared.extend(options::write(self.scope, &OWNER, setup)?);

        let others = options::write(self.scope, &ROLES[OWNER.len()..], setup)?;
        let both = options::write(self.scope, &SECTION, setup)?;
        let main = key(&["config"]);

        if is_everywhere {
            self.settings(&main, &shared)?;
            self.settings(&main, &others)?;

            for own in &POWERS {
                match option(setup, NAME, own.name).and_then(Value::as_text) {
                    Some("on") => {
                        return Err(format!(
                            "`{0} = \"on\"` of the setup `{1}` is for all of Krabb, and Krabb does nothing with it \
                             there. Write it in a setup for each `channel` or `client` that gets it",
                            own.name, setup.name
                        ));
                    }

                    Some(_) => {
                        self.off.insert(own.key);
                    }

                    None => {}
                }
            }
        }

        for (table, id, own) in
            [("channels", channel, &CHANNEL[..]), ("clients", client, &CLIENT[..])]
        {
            if let Some(id) = id {
                let place = key(&["config", table, id]);

                self.settings(&place, &shared)?;
                self.settings(&place, &powers)?;

                if table == "channels" {
                    self.settings(&place, &others)?;
                }

                self.settings(&place, &both)?;
                self.settings(&place, &options::write(self.scope, own, setup)?)?;
                self.tables.push(place);
            }
        }

        setup.listed("channels").try_for_each(|channel| self.people(channel))?;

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

    /// Whom a channel answers. A member is the least that somebody with a name can be.
    fn people(&mut self, channel: &Block) -> Result<(), String> {
        if self.scope == Scope::Project {
            return Err(format!(
                "the channel `{}` names people, and whoever imports the file of a project would hand their Krabb to \
                 them. Use it with `--home`",
                channel.name
            ));
        }

        let platform = channel.field("platform").and_then(|field| field.value.as_text());

        let (Some(platform), Some(people)) = (platform, channel.field("people")) else {
            return Err(format!("the channel `{}` names nobody", channel.name));
        };

        let place = key(&["config", "channels", platform]);

        self.tables.push(place.clone());
        self.settings(&place, &[(key(&["member"]), people.value.clone())])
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

    fn finish(self) -> Result<Vec<Output>, String> {
        let plugins: Vec<_> = self.plugins.into_values().collect();

        let settings = self.outputs.into_vec().into_iter().filter_map(|output| match output {
            Output::Entry { key, value, .. } => Some((key, value)),
            _ => None,
        });

        let tables = self.tables.into_iter().map(|table| (table, Value::Map(Vec::new())));
        let mut settings = Settings { all: settings.chain(tables).collect(), off: self.off };

        settings.hold_back(self.scope, &plugins);

        if let Some(wrong) = settings.mistake(self.scope) {
            return Err(wrong);
        }

        let entries = [
            ("version", text(VERSION)),
            ("config", settings.into_config()),
            ("plugins", Value::List(plugins)),
        ];

        let entry = |(name, value)| Output::Entry {
            path: KRABBFILE.to_owned(),
            format: Format::Toml,
            key: key(&[name]),
            value,
        };

        Ok(entries.map(entry).into())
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
    } else if let (None, Some(_), Some(name)) = (channel, client, has(&ROLES[OWNER.len()..])) {
        (name, "a channel or all of Krabb. Whoever sits at a client is its owner".to_owned())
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
