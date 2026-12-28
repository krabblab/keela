//! What counts for the file as a whole, whichever setups say it.
//!
//! An import puts all of it in the place of what Krabb had, so what the file does not say counts as well.

use std::collections::BTreeSet;

use keela_target::values::{get, texts};
use keela_target::{Scope, Value};

use crate::options::{CLIENTS, POWERS, ROLES};

/// The names that lead to a setting, from the top of the file.
pub type Key = Vec<String>;

/// The channels that Krabb 0.1.4 has plugins for. One that comes later names nobody, and then it gets no tools.
pub const CHANNELS: [&str; 5] = ["telegram", "discord", "slack", "signal", "whatsapp"];

/// What a plugin says that is a channel.
pub const IS_CHANNEL: &str = "channel";

/// What makes a sender more than a stranger.
const NAMES: [&str; 3] = ["owner", "admin", "member"];

pub const MOST_AGENTS: usize = 64;

/// What Krabb takes for `task_ceiling_seconds` when nobody says it.
const CEILING: i64 = 86_400;

pub struct Settings {
    pub all: Vec<(Key, Value)>,
    /// What is off everywhere, unless a channel or a client has it on.
    pub off: BTreeSet<&'static str>,
}

impl Settings {
    /// Says what Krabb would take for on when nobody says it.
    ///
    /// With a preset or a role anywhere, tools and commands are on for every client, and for everybody whom a
    /// channel names. See `effective` and `client` in
    /// <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-runtime/src/access.rs>.
    pub fn hold_back(&mut self, scope: Scope, plugins: &[Value]) {
        let mut off = self.off.clone();

        if scope == Scope::Project && self.has_roles() {
            off.insert("shell");
        }

        if off.is_empty() {
            return;
        }

        for name in &self.off {
            self.all.push((key(&["config", name]), Value::Bool(false)));
        }

        for [table, id] in self.places(plugins) {
            for name in &off {
                let key = key(&["config", &table, &id, name]);

                if !self.all.iter().any(|(other, _)| *other == key) {
                    self.all.push((key, Value::Bool(false)));
                }
            }
        }
    }

    fn has_roles(&self) -> bool {
        self.all.iter().any(|(key, _)| {
            let inner = match key.get(1).map(String::as_str) {
                Some("channels" | "clients") => key.get(3),
                _ => key.get(1),
            };

            inner.is_some_and(|name| name == "preset" || name == "roles")
        })
    }

    /// Every client and channel that Krabb, the plugins, or the setups know.
    fn places(&self, plugins: &[Value]) -> Vec<[String; 2]> {
        let is_channel = |plugin: &&Value| {
            get(plugin, "capabilities")
                .and_then(texts)
                .is_some_and(|all| all.iter().any(|one| one == IS_CHANNEL))
        };

        let known = CLIENTS.map(|id| ("clients", id)).into_iter();
        let known = known.chain(CHANNELS.map(|id| ("channels", id)));

        let installed = plugins.iter().filter(is_channel);
        let installed = installed.filter_map(|plugin| get(plugin, "id")?.as_text());

        let said = self.all.iter().filter_map(|(key, _)| match key.as_slice() {
            [_, table, id, ..] if table == "channels" => Some(id.as_str()),
            _ => None,
        });

        let mut found: Vec<_> = known
            .chain(installed.chain(said).map(|id| ("channels", id)))
            .map(|(table, id)| [table.to_owned(), id.to_owned()])
            .collect();

        let mut seen = BTreeSet::new();

        found.retain(|place| seen.insert(place.clone()));
        found
    }

    /// What Krabb would refuse, not do, or do for strangers.
    pub fn mistake(&self, scope: Scope) -> Option<String> {
        self.open_channel(scope)
            .or_else(|| self.shell_without_tools())
            .or_else(|| self.too_many_agents())
            .or_else(|| self.low_ceiling())
    }

    /// Everybody who finds a channel can write to it, and without a name in it, everybody is the same.
    fn open_channel(&self, scope: Scope) -> Option<String> {
        let names_somebody = |id: &str| {
            NAMES.iter().any(|name| match self.get(&["config", "channels", id, name]) {
                Some(Value::List(people)) => !people.is_empty(),
                value => value.is_some(),
            })
        };

        self.on().find_map(|(table, id, name)| {
            let home = match scope {
                Scope::Project => ". Only a setup with `--home` can do that, so take it out here",
                Scope::Home => "",
            };

            (table == "channels" && !names_somebody(id)).then(|| {
                format!(
                    "the channel `{id}` has `{name}` on and names nobody, so every stranger there could use it. Name \
                     people with `owner`, `admin`, or `member`{home}"
                )
            })
        })
    }

    /// Krabb runs no commands where it has no tools.
    fn shell_without_tools(&self) -> Option<String> {
        self.on().find_map(|(table, id, name)| {
            let tools = self.get(&["config", table, id, "tools"]);

            (name == "shell" && tools == Some(&Value::Bool(false))).then(|| {
                format!(
                    "`shell` is on and `tools` is off for `{id}`, and Krabb runs no commands without tools. Turn \
                     `tools` on there, or take `shell` out"
                )
            })
        })
    }

    fn too_many_agents(&self) -> Option<String> {
        let count =
            self.all.iter().filter(|(key, _)| key.get(1).is_some_and(|one| one == "agents"));

        let count = count.count();

        (count > MOST_AGENTS).then(|| {
            format!("the setup has {count} agents, and Krabb takes {MOST_AGENTS}. Take some out")
        })
    }

    fn low_ceiling(&self) -> Option<String> {
        let seconds = |name: &str| match self.get(&["config", "inference", name]) {
            Some(Value::Int(seconds)) => Some(*seconds),
            _ => None,
        };

        let wanted = seconds("task_seconds")?;
        let ceiling = seconds("task_ceiling_seconds").unwrap_or(CEILING);

        (wanted > ceiling).then(|| {
            format!(
                "`task_seconds` is {wanted}, and Krabb refuses more than `task_ceiling_seconds`, which is {ceiling}. \
                 Raise that one, or make the other smaller"
            )
        })
    }

    /// Where tools or commands are on: the table, the ID, and which of both.
    fn on(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.all.iter().filter(|(_, value)| *value == Value::Bool(true)).filter_map(|(key, _)| {
            match key.as_slice() {
                [_, table, id, name] if POWERS.iter().any(|own| own.key == name) => {
                    Some((table.as_str(), id.as_str(), name.as_str()))
                }

                _ => None,
            }
        })
    }

    fn get(&self, names: &[&str]) -> Option<&Value> {
        self.all.iter().find(|(key, _)| key.iter().eq(names)).map(|(_, value)| value)
    }

    /// The table `config` with everything in it.
    pub fn into_config(self) -> Value {
        let mut config = Value::Map(Vec::new());

        for (key, value) in self.all {
            put(&mut config, &key[1..], value);
        }

        config
    }
}

fn put(table: &mut Value, key: &[String], value: Value) {
    let (Value::Map(entries), Some((name, rest))) = (table, key.split_first()) else {
        return;
    };

    let place = entries.iter().position(|(other, _)| other == name).unwrap_or_else(|| {
        entries.push((name.clone(), Value::Map(Vec::new())));
        entries.len() - 1
    });

    if rest.is_empty() {
        // A table that has to be there can have something in it already.
        if value != Value::Map(Vec::new()) {
            entries[place].1 = value;
        }
    } else {
        put(&mut entries[place].1, rest, value);
    }
}

pub fn key(names: &[&str]) -> Key {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Whether an option sets a preset or a role, which one of anywhere is enough for.
pub fn is_role(name: &str) -> bool {
    name == "preset" || ROLES.iter().any(|own| own.name == name)
}
