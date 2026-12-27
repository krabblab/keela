//! Turns the files of Hermes into blocks.

use std::collections::{BTreeMap, BTreeSet};

use keela_target::env::{self, Variable};
use keela_target::skills::NO_FIELD;
use keela_target::values::{block, entries, field, get, part, text};
use keela_target::{Block, Draft, Existing, Export, Field, Value, section, yaml};

use crate::describe::{NAME, TITLE, description};
use crate::{channels, places, schedules, servers, settings, skills, variables};

/// More servers than anybody has in one file. Keela refuses an export with thousands of parts, and then nothing at all
/// would come out of it.
const MOST_BLOCKS: usize = 100;

/// Why an entry with a `null` is left out.
const NULL: &str = "it has a `null`, which says nothing";

/// The reasons that only say that a setup has no field for something.
const PLAIN: [&str; 5] =
    [servers::NOTHING, settings::NOTHING, settings::KEPT, schedules::NOTHING, NO_FIELD];

/// What a person has becomes one setup, which needs a name.
const PERSONAL: &str = "personal";

const MAIN: &str = "SKILL.md";

/// The names of the skills that Hermes brings along and updates, each with a checksum behind a colon:
/// <https://hermes-agent.nousresearch.com/docs/user-guide/features/skills#bundled-skill-updates-hermes-skills-reset>.
const BUNDLED: &str = ".bundled_manifest";

pub fn export(files: &[Existing]) -> Export {
    let mut reader = Reader { draft: Draft::new(description(), &PLAIN) };

    let all = reader.read(files, places::SETTINGS, yaml::read);
    let all = all.as_ref();

    let (settings, options) = all.map(|all| reader.settings(all)).unwrap_or_default();
    let instructions = files.iter().find(|file| file.path == places::INSTRUCTIONS);
    let instructions = instructions.and_then(|file| section::read(&file.text));

    let skills = reader.skills(files);

    let servers = all.and_then(|all| get(all, servers::KEY));
    let servers = servers.map(|all| reader.servers(all)).unwrap_or_default();

    let channels = reader.channels(files);

    let jobs = reader.read(files, places::JOBS, schedules::read_file);
    let schedules = jobs.map(|jobs| reader.schedules(&jobs, &channels)).unwrap_or_default();

    let listed = |name: &str, blocks: Vec<Block>| {
        let blocks: Vec<_> = blocks.into_iter().map(Value::Block).collect();

        (!blocks.is_empty()).then(|| field(name, Value::List(blocks)))
    };

    let fields: Vec<_> = instructions
        .map(|instructions| field("instructions", text(instructions)))
        .into_iter()
        .chain(settings)
        .chain(listed("skills", skills))
        .chain(listed("mcp", servers))
        .chain(listed("channels", channels))
        .chain(listed("schedules", schedules))
        .chain(part(NAME, options))
        .collect();

    let main = (!fields.is_empty()).then(|| block("setup", PERSONAL, fields));
    let main = main.and_then(|setup| reader.draft.take(places::SETTINGS, setup));

    reader.others(files);

    Export { blocks: main.into_iter().collect(), left: reader.draft.into_left() }
}

type Read = fn(&str, &str, &mut Vec<String>) -> Result<Value, String>;

struct Reader {
    draft: Draft,
}

impl Reader {
    fn read(&mut self, files: &[Existing], path: &str, read: Read) -> Option<Value> {
        let file = files.iter().find(|file| file.path == path)?;
        let mut empty = Vec::new();

        match read(&file.text, TITLE, &mut empty) {
            Ok(all) => {
                for key in empty {
                    self.draft.leave(&at(&key), NULL);
                }

                Some(all)
            }

            Err(why) => {
                self.draft.leave(path, &why);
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
        let mut found = Vec::new();

        let others = variables::others(all).into_iter().chain(channels::tokens()).collect();

        for (name, server) in entries(all) {
            let what = at(&format!("{}.{name}", servers::KEY));
            let mut left = Vec::new();

            let read = servers::read(name, server, &others, &mut left);

            self.add(&what, read, left, &mut found);
        }

        found
    }

    /// The values in this file are secrets, so nothing of it is shown but what says who can write to Hermes.
    fn channels(&mut self, files: &[Existing]) -> Vec<Block> {
        let Some(file) = files.iter().find(|file| file.path == places::VARIABLES) else {
            return Vec::new();
        };

        let Ok(all) = env::read(&file.text) else {
            self.draft.leave(
                places::VARIABLES,
                "it has a line that programs read in different ways, so nobody can say who can write to Hermes",
            );

            return Vec::new();
        };

        // The last one counts, and one without a value is not there.
        let value_of = |name: &str| {
            let variable = all.iter().rev().find(|variable| variable.name == name);

            variable.map(|Variable { value, .. }| value.trim()).filter(|value| !value.is_empty())
        };

        let mut left = Vec::new();
        let read = channels::read(&value_of, &mut left);
        let mut found = Vec::new();

        for (platform, channel) in read {
            self.add(
                &format!("{}, {platform}", places::VARIABLES),
                channel,
                Vec::new(),
                &mut found,
            );
        }

        for (name, why) in left {
            self.draft.leave(&format!("{}, `{name}`", places::VARIABLES), &why);
        }

        if all.iter().any(|variable| !channels::is_known(&variable.name)) {
            self.draft.leave(
                &format!("{}, its other variables", places::VARIABLES),
                "they can have passwords and keys, and a setup only has the names of those that it needs",
            );
        }

        found
    }

    fn schedules(&mut self, jobs: &Value, channels: &[Block]) -> Vec<Block> {
        let mut found = Vec::new();

        for (name, job) in schedules::all(jobs) {
            let what = format!("{}, `{name}`", places::JOBS);
            let mut left = Vec::new();

            let read = schedules::read(&name, job, channels, &mut left);

            if let (Ok(_), Some(id)) = (&read, schedules::other_id(job)) {
                self.draft.leave(
                    &what,
                    &format!(
                        "a setup makes a job of its own. Before you apply it here, take this one out with \
                         `hermes cron remove {id}`, or both run"
                    ),
                );
            }

            self.add(&what, read, left, &mut found);
        }

        found
    }

    /// Takes a block that was read, or says why there is none.
    fn add(
        &mut self,
        what: &str,
        read: Result<Block, String>,
        left: Vec<(String, String)>,
        found: &mut Vec<Block>,
    ) {
        if found.len() >= MOST_BLOCKS {
            self.draft.leave(what, "there are too many of them in this file");
            return;
        }

        match read {
            Ok(one) => {
                if let Some(one) = self.draft.take(what, one) {
                    self.draft.leave_all(what, quoted(left));
                    found.push(one);
                }
            }

            Err(why) => self.draft.leave(what, &why),
        }
    }

    fn skills(&mut self, files: &[Existing]) -> Vec<Block> {
        let files: BTreeMap<_, _> = files
            .iter()
            .filter_map(|file| Some((file.path.strip_prefix(places::SKILLS)?, file)))
            .collect();

        let bundled = files.get(BUNDLED).map(|file| file.text.as_str()).unwrap_or_default();
        let bundled =
            bundled.lines().map(|line| line.split_once(':').map_or(line, |(name, _)| name));
        let bundled: BTreeSet<_> = bundled.map(str::trim).collect();

        let mut found = Vec::new();

        for folder in folders(files.keys().copied()) {
            let what = format!("{}{folder}", places::SKILLS);
            let name = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            let mut left = Vec::new();

            let inner =
                files.iter().filter_map(|(path, file)| Some((path.strip_prefix(folder)?, *file)));

            let read = skills::read(name, &inner.collect(), &mut left);

            // Hermes brings these along by itself.
            if bundled.contains(name)
                || read.as_ref().is_ok_and(|skill| bundled.contains(skill.name.as_str()))
            {
                continue;
            }

            if folder.trim_end_matches('/').contains('/') {
                self.draft.leave(
                    &what,
                    &format!(
                        "a setup writes this skill to `{}{name}/`. Move it there, and export again",
                        places::SKILLS
                    ),
                );

                continue;
            }

            match read {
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

/// The folders of all skills, each with a `/` at its end. One can be in the folder of a category, and what is in the folder
/// of a skill belongs to it. Hermes keeps things for itself in folders with a dot.
fn folders<'p>(paths: impl Iterator<Item = &'p str>) -> Vec<&'p str> {
    let mut found: Vec<&str> = Vec::new();

    for path in paths {
        let Some(folder) = path.strip_suffix(MAIN).filter(|folder| folder.ends_with('/')) else {
            continue;
        };

        if folder.starts_with('.') || folder.contains("/.") {
            continue;
        }

        found.push(folder);
    }

    let is_outer =
        |folder: &&str| !found.iter().any(|other| other != folder && folder.starts_with(other));

    found.iter().copied().filter(is_outer).collect()
}

/// A place in the settings as it stands in a line for people.
fn at(key: &str) -> String {
    format!("{}, `{key}`", places::SETTINGS)
}

fn quoted(left: Vec<(String, String)>) -> Vec<(String, String)> {
    left.into_iter().map(|(key, why)| (format!("`{key}`"), why)).collect()
}
