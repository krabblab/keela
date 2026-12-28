//! Turns the files of OpenClaw into blocks.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::skills::NO_FIELD;
use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Draft, Existing, Export, Field, Value, json, section};

use crate::describe::{NAME, TITLE, description};
use crate::options::DM_SCOPE;
use crate::{channels, places, servers, settings, skills};

/// More servers than anybody has in one file. Keela refuses an export with thousands of parts, and then nothing at all
/// would come out of it.
const MOST_BLOCKS: usize = 100;

/// Why an entry with a `null` is left out.
const NULL: &str = "it has a `null`, which says nothing";

/// The reasons that only say that a setup has no field for something.
const PLAIN: [&str; 4] = [servers::NOTHING, settings::NOTHING, settings::KEPT, NO_FIELD];

/// How OpenClaw keeps conversations apart when nothing says so: not at all.
const TOGETHER: &str = "main";

/// What a person has becomes one setup, which needs a name.
const PERSONAL: &str = "personal";

pub fn export(files: &[Existing]) -> Export {
    let mut reader = Reader { draft: Draft::new(description(), &PLAIN) };

    let all = reader.json(files);
    let all = all.as_ref();

    let (settings, options) = all.map(|all| reader.settings(all)).unwrap_or_default();
    let instructions = files.iter().find(|file| file.path == places::INSTRUCTIONS);
    let instructions = instructions.and_then(|file| section::read(&file.text));

    let skills = reader.skills(files);
    let servers = all.map(|all| reader.servers(all)).unwrap_or_default();
    let channels = all.map(|all| reader.channels(all)).unwrap_or_default();

    let listed = |name: &str, blocks: Vec<Block>| {
        let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    // OpenClaw has one conversation for all people by itself, and a setup would have one for each.
    let people: usize = channels.iter().map(|channel| channel.words("people").count()).sum();
    let is_chosen = options.iter().any(|one| one.name == DM_SCOPE.name);
    let one_for_all = (people > 1 && !is_chosen).then(|| field(DM_SCOPE.name, text(TOGETHER)));
    let options = options.into_iter().chain(one_for_all).collect();

    let fields: Vec<_> = instructions
        .map(|instructions| field("instructions", text(instructions)))
        .into_iter()
        .chain(settings)
        .chain(listed("skills", skills))
        .chain(listed("mcp", servers))
        .chain(listed("channels", channels))
        .chain(part(NAME, options))
        .collect();

    let main = (!fields.is_empty()).then(|| block("setup", PERSONAL, fields));
    let main = main.and_then(|setup| reader.draft.take(places::SETTINGS, setup));

    reader.others(files);

    Export { blocks: main.into_iter().collect(), left: reader.draft.into_left() }
}

struct Reader {
    draft: Draft,
}

impl Reader {
    fn json(&mut self, files: &[Existing]) -> Option<Value> {
        let file = files.iter().find(|file| file.path == places::SETTINGS)?;
        let mut empty = Vec::new();

        match json::read(&file.text, TITLE, &mut empty) {
            Ok(all) => {
                for key in empty {
                    self.draft.leave(&at(&key), NULL);
                }

                Some(all)
            }

            Err(_) => {
                self.draft.leave(
                    places::SETTINGS,
                    "Keela only reads it when each name is in double quotes, and OpenClaw takes more than that. \
                     `openclaw config set` writes the whole file that way, without its comments",
                );

                None
            }
        }
    }

    fn settings(&mut self, all: &Value) -> (Vec<Field>, Vec<Field>) {
        let mut left = Vec::new();
        let (fields, own) = settings::read(all, &mut left);

        for (key, why) in left {
            self.draft.leave(&at(&key), &why);
        }

        // Each by itself, so that one that breaks a rule does not take the others along.
        let fields = fields.into_iter().filter(|one| self.is_fine(&one.name, one)).collect();

        let own = own.into_iter().filter(|one| {
            let alone = part(NAME, vec![one.clone()]);

            alone.is_some_and(|alone| self.is_fine(&one.name, &alone))
        });

        (fields, own.collect())
    }

    /// Whether Keela takes a field in a setup.
    fn is_fine(&mut self, what: &str, one: &Field) -> bool {
        let alone =
            Export { blocks: vec![block("setup", "a", vec![one.clone()])], left: Vec::new() };

        match description().mistakes_in_export(&alone).first() {
            Some(mistake) => {
                self.draft.leave(&at(what), mistake);
                false
            }

            None => true,
        }
    }

    fn servers(&mut self, all: &Value) -> Vec<Block> {
        let servers = servers::KEY.iter().try_fold(all, |value, name| get(value, name));

        self.each(&servers::KEY.join("."), servers, servers::read)
    }

    fn channels(&mut self, all: &Value) -> Vec<Block> {
        let found = get(all, channels::KEY);

        if found.is_some_and(|found| get(found, channels::DEFAULTS).is_some()) {
            self.draft.leave(&at("channels.defaults"), channels::NOTHING);
        }

        let read = |name: &str, channel: &Value, left: &mut Vec<(String, String)>| {
            let read = channels::read(name, channel, left)?;

            if channels::holds_back(all, name, &read) {
                return Err("`commands.allowFrom` lets only some of its people give a command, and in a setup all of them \
                            can"
                    .to_owned());
            }

            Ok(read)
        };

        self.each(channels::KEY, Some(&channels::effective(all)), read)
    }

    /// Reads all entries with a name at a place, each of which is a block.
    fn each(
        &mut self,
        place: &str,
        all: Option<&Value>,
        read: impl Fn(&str, &Value, &mut Vec<(String, String)>) -> Result<Block, String>,
    ) -> Vec<Block> {
        let mut found = Vec::new();

        for (name, one) in all.map(entries).unwrap_or_default() {
            let what = at(&format!("{place}.{name}"));

            if found.len() >= MOST_BLOCKS {
                self.draft.leave(&what, "there are too many of them in this file");
                continue;
            }

            let mut left = Vec::new();

            match read(name, one, &mut left) {
                Ok(one) => {
                    if let Some(one) = self.draft.take(&what, one) {
                        self.draft.leave_all(&what, quoted(left));
                        found.push(one);
                    }
                }

                Err(why) => self.draft.leave(&what, &why),
            }
        }

        found
    }

    fn skills(&mut self, files: &[Existing]) -> Vec<Block> {
        let mut folders: BTreeMap<&str, BTreeMap<&str, &Existing>> = BTreeMap::new();

        for file in files {
            let Some(path) = file.path.strip_prefix(places::SKILLS) else {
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
            let what = format!("{}{name}/", places::SKILLS);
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

    /// Names what is there and what no setup can hold.
    fn others(&mut self, files: &[Existing]) {
        let left: BTreeSet<_> = files.iter().filter_map(|file| places::stays(&file.path)).collect();

        for (what, why) in left {
            self.draft.leave(what, why);
        }
    }
}

/// A place in the settings as it stands in a line for people.
fn at(key: &str) -> String {
    format!("{}, `{key}`", places::SETTINGS)
}

fn quoted(left: Vec<(String, String)>) -> Vec<(String, String)> {
    left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect()
}
