//! Works out what has to change so that a target has a setup, and changes nothing.
//!
//! Everything is done in memory first, so what is shown is what will be written.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use cap_std::ambient_authority;
use cap_std::fs::Dir;
use keela_target::{Ability, Output, Part as TextPart, Value};

use crate::ownership::{Able, Made, Owned, Ownership, Part};
use crate::shared::{self, Edited};

/// Larger than any file of an agent, and small enough to work on in memory.
const MOST_BYTES: u64 = 16_000_000;

/// What one target needs for a setup.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub target: String,
    /// The proposal has to be one that the description of its target allows.
    pub outputs: Vec<Output>,
    pub abilities: Vec<Ability>,
}

/// A setup that is about to go into a folder.
pub struct Request<'a> {
    pub root: &'a Path,
    /// The file of the setup.
    pub source: &'a str,
    /// The name between the marks of a section.
    pub section: &'a str,
    pub wanted: &'a [Wanted],
    /// Only this target changes. Without it, a target that the setup no longer names loses its parts.
    pub only: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Add,
    Change,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub action: Action,
    pub target: String,
    pub part: Part,
    /// The names of the secrets that it receives.
    pub secrets: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityChange {
    pub action: Action,
    pub target: String,
    pub ability: Ability,
    /// What it did until now.
    pub before: Option<String>,
}

/// Something about one file that people have to know.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
    pub path: String,
    pub why: String,
}

/// A file as it is, and as it has to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub is_executable: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub abilities: Vec<AbilityChange>,
    /// How many parts are there already as they have to be.
    pub unchanged: usize,
    /// What stays although one could think that it goes.
    pub notes: Vec<Note>,
    /// What has to be settled first. With one of these, nothing may be changed.
    pub conflicts: Vec<Note>,
    /// The secrets that have no value here.
    pub missing: BTreeSet<String>,
    /// Every file with a change, in the order of their paths.
    pub files: Vec<FileChange>,
    /// What Keela owns once all of this is done. It is only right for the record that the plan was made
    /// with, because a new one has another salt each time until something is written down.
    pub owned: Vec<Owned>,
    pub made: BTreeSet<Made>,
    pub able: Vec<Able>,
}

/// Compares what a setup needs with what is there. `value_of` gives the value of a secret, when
/// there is one.
///
/// # Errors
///
/// Fails when the folder cannot be opened. What is wrong with one file is a conflict in the plan.
pub fn plan(
    request: &Request<'_>,
    ownership: &Ownership,
    value_of: impl Fn(&str) -> Option<String>,
) -> io::Result<Plan> {
    let is_mine = |target: &str, source: &str| {
        source == request.source && request.only.is_none_or(|only| only == target)
    };

    let (mine, others): (Vec<_>, Vec<_>) =
        ownership.owned().iter().cloned().partition(|one| is_mine(&one.target, &one.source));

    let mut planner = Planner {
        folder: Dir::open_ambient_dir(request.root, ambient_authority())?,
        source: request.source,
        section: request.section,
        salt: ownership.salt(),
        secrets: BTreeMap::new(),
        plan: Plan { owned: others.clone(), made: ownership.made().clone(), ..Plan::default() },
    };

    let mut paths: BTreeMap<&str, Sides<'_>> = BTreeMap::new();

    for owned in &mine {
        paths.entry(owned.part.path()).or_default().mine.push(owned);
    }

    for wanted in request.wanted {
        for output in &wanted.outputs {
            planner.fill(output, &value_of);
            paths.entry(output.path()).or_default().wanted.push((&wanted.target, output));
        }
    }

    for (path, Sides { mine, wanted }) in paths {
        if let Err(why) = planner.compare(path, &mine, &wanted, &others) {
            planner.plan.conflicts.push(Note { path: path.to_owned(), why });
        }
    }

    planner.compare_abilities(request.wanted, ownership.able(), is_mine);

    let mut plan = planner.plan;

    if plan.conflicts.is_empty() && !Ownership::is_possible(&plan.owned, &plan.made, &plan.able) {
        plan.conflicts.push(Note {
            path: request.source.to_owned(),
            why: "two targets or two setups need the same place in different ways".to_owned(),
        });
    }

    Ok(plan)
}

/// Both sides of one file.
#[derive(Default)]
struct Sides<'a> {
    /// What this setup has there already.
    mine: Vec<&'a Owned>,
    /// What it needs there, with the target of each.
    wanted: Vec<(&'a str, &'a Output)>,
}

struct Planner<'a> {
    folder: Dir,
    source: &'a str,
    section: &'a str,
    salt: &'a str,
    /// The values of the secrets that somebody needs. One without a value has none here.
    secrets: BTreeMap<String, Option<String>>,
    plan: Plan,
}

/// A file while it is worked on.
struct Working<'p> {
    path: &'p str,
    text: Option<String>,
    is_executable: bool,
    made: BTreeSet<Vec<String>>,
}

impl Planner<'_> {
    fn fill(&mut self, output: &Output, value_of: &impl Fn(&str) -> Option<String>) {
        for name in secrets_of(output) {
            if self.secrets.contains_key(&name) {
                continue;
            }

            let value = value_of(&name).filter(|value| !value.is_empty());

            if value.is_none() {
                self.plan.missing.insert(name.clone());
            }

            self.secrets.insert(name, value);
        }
    }

    /// Everything about one file. An error is why nothing can be done with it.
    fn compare(
        &mut self,
        path: &str,
        mine: &[&Owned],
        wanted: &[(&str, &Output)],
        others: &[Owned],
    ) -> Result<(), String> {
        for (_, output) in wanted {
            if let Some(other) = others.iter().find(|other| is_in_the_way(&other.part, output)) {
                return Err(format!(
                    "the setup {} has it for `{}` already. Remove it there first",
                    other.source, other.target
                ));
            }
        }

        let (text, is_executable) = match self.read(path)? {
            Some((text, is_executable)) => (Some(text), is_executable),
            None => (None, false),
        };

        let made = self.plan.made.iter().filter(|made| made.path == path);
        let made = made.map(|made| made.key.clone()).collect();
        let before = text.clone();
        let was_executable = is_executable;
        let mut file = Working { path, text, is_executable, made };

        // What goes away makes room for what comes.
        let is_gone = |owned: &&&Owned| {
            !matches!(owned.part, Part::Item { .. })
                && !wanted.iter().any(|(_, output)| self.is_for(&owned.part, output))
        };

        let gone: Vec<_> = mine.iter().filter(is_gone).collect();

        for owned in gone {
            self.remove(&mut file, owned)?;
        }

        self.compare_items(&mut file, mine, wanted)?;

        for (target, output) in wanted {
            let old = mine.iter().find(|owned| self.is_for(&owned.part, output)).copied();

            match output {
                Output::File { text, is_executable, .. } => {
                    self.whole(&mut file, target, text, *is_executable, old)?;
                }

                Output::Section { text, .. } => self.part_of_text(&mut file, target, text, old)?,
                Output::Entry { .. } => self.entry(&mut file, target, output, old)?,

                Output::Item { .. } => {}
            }
        }

        self.clean(&mut file)?;

        self.plan.made.retain(|made| made.path != path);

        let made = file.made.into_iter().map(|key| Made { path: path.to_owned(), key });

        self.plan.made.extend(made);

        if file.text != before || (file.text.is_some() && file.is_executable != was_executable) {
            self.plan.files.push(FileChange {
                path: path.to_owned(),
                before,
                after: file.text,
                is_executable: file.is_executable,
            });
        }

        Ok(())
    }

    /// Whether something that Keela wrote is where this has to go.
    fn is_for(&self, part: &Part, output: &Output) -> bool {
        match (part, output) {
            (Part::File { .. }, Output::File { .. }) => true,
            (Part::Section { name, .. }, Output::Section { .. }) => name == self.section,

            (Part::Entry { key, format, .. }, Output::Entry { key: other, format: way, .. }) => {
                key == other && format == way
            }

            _ => false,
        }
    }

    fn whole(
        &mut self,
        file: &mut Working<'_>,
        target: &str,
        text: &str,
        is_executable: bool,
        old: Option<&Owned>,
    ) -> Result<(), String> {
        let print = shared::print_text(text, self.salt);
        let part = Part::File { path: file.path.to_owned() };

        let found = file.text.as_deref().map(|found| shared::print_text(found, self.salt));
        let is_right = file.is_executable == is_executable || cfg!(not(unix));

        let step = step(found.as_deref(), &print, old, is_right)?;

        if step == Step::Theirs {
            self.note(file.path, "it is there already as the setup needs it, and stays yours");

            return Ok(());
        }

        if let Step::Do(action) = step {
            file.text = Some(text.to_owned());
            file.is_executable = is_executable;
            self.change(action, target, &part, BTreeSet::new());
        } else {
            self.plan.unchanged += 1;
        }

        self.own(target, part, print);

        Ok(())
    }

    fn part_of_text(
        &mut self,
        file: &mut Working<'_>,
        target: &str,
        text: &str,
        old: Option<&Owned>,
    ) -> Result<(), String> {
        let print = shared::print_section(text, self.salt);
        let part = Part::Section { path: file.path.to_owned(), name: self.section.to_owned() };

        let before = file.text.clone().unwrap_or_default();
        let found = shared::section(&before, self.section).map_err(|error| error.to_string())?;
        let found = found.map(|found| shared::print_text(found, self.salt));

        let step = step(found.as_deref(), &print, old, true)?;

        if step == Step::Theirs {
            self.note(file.path, "its section is there already, and stays yours");

            return Ok(());
        }

        if let Step::Do(action) = step {
            let after = shared::put_section(&before, self.section, text);

            self.made(file, Vec::new());
            file.text = Some(after.map_err(|error| error.to_string())?);
            self.change(action, target, &part, BTreeSet::new());
        } else {
            self.plan.unchanged += 1;
        }

        self.own(target, part, print);

        Ok(())
    }

    fn entry(
        &mut self,
        file: &mut Working<'_>,
        target: &str,
        output: &Output,
        old: Option<&Owned>,
    ) -> Result<(), String> {
        let Output::Entry { path, format, key, value } = output else { return Ok(()) };

        let fill = |name: &str| self.value_of(name);
        let print = shared::print(*format, value, &fill, self.salt);
        let before = file.text.clone().unwrap_or_default();
        let part = Part::Entry { path: path.clone(), format: *format, key: key.clone() };

        let found =
            shared::entry(&before, *format, key, self.salt).map_err(|error| error.to_string())?;

        let secrets = secrets_of(output);
        let is_known = secrets.is_disjoint(&self.plan.missing);

        let step = step(found.as_deref(), &print, old, is_known)
            .map_err(|why| format!("`{}`: {why}", key.join(".")))?;

        if step == Step::Theirs {
            let why = format!("`{}` is there already, and stays yours", key.join("."));

            self.note(file.path, &why);

            return Ok(());
        }

        if let Step::Do(action) = step {
            let edited = shared::put_entry(&before, *format, key, value, &fill)
                .map_err(|error| error.to_string())?;

            self.take(file, edited);
            self.change(action, target, &part, secrets);
        } else {
            self.plan.unchanged += 1;
        }

        self.own(target, part, print);

        Ok(())
    }

    /// Items have no names, so the ones of Keela are found by what they say.
    fn compare_items(
        &mut self,
        file: &mut Working<'_>,
        mine: &[&Owned],
        wanted: &[(&str, &Output)],
    ) -> Result<(), String> {
        let mut old: Vec<_> =
            mine.iter().filter(|owned| matches!(owned.part, Part::Item { .. })).collect();

        let mut new = Vec::new();

        for (target, output) in wanted {
            let Output::Item { path, format, key, value } = output else { continue };

            let part = Part::Item { path: path.clone(), format: *format, key: key.clone() };
            let print = shared::print(*format, value, &|name| self.value_of(name), self.salt);
            let is_known = secrets_of(output).is_disjoint(&self.plan.missing);

            let found = shared::items(file.text(), *format, key, self.salt)
                .map_err(|error| error.to_string())?;

            let is_there = is_known && found.contains(&print);

            let same = old.iter().position(|owned| {
                owned.part == part && owned.target == **target && owned.prints.contains(&print)
            });

            match same {
                Some(same) if is_there => {
                    old.remove(same);
                    self.plan.unchanged += 1;
                    self.own(target, part, print);
                }

                _ if is_there => {
                    let why =
                        format!("an item of `{}` is there already, and stays yours", key.join("."));

                    self.note(file.path, &why);
                }

                _ => new.push((*target, *output, part, print)),
            }
        }

        for owned in old {
            // One that takes its place is a change for people, and not two.
            let next = new
                .iter()
                .position(|(target, _, part, _)| *part == owned.part && *target == owned.target);

            let is_gone = self.remove_item(file, owned)?;

            match next {
                Some(next) => {
                    let (target, output, part, print) = new.remove(next);
                    let action = if is_gone { Action::Change } else { Action::Add };

                    self.add_item(file, action, target, output, part, print)?;
                }

                None if is_gone => {
                    self.change(Action::Remove, &owned.target, &owned.part, BTreeSet::new());
                }

                None => {}
            }
        }

        for (target, output, part, print) in new {
            self.add_item(file, Action::Add, target, output, part, print)?;
        }

        Ok(())
    }

    fn add_item(
        &mut self,
        file: &mut Working<'_>,
        action: Action,
        target: &str,
        output: &Output,
        part: Part,
        print: String,
    ) -> Result<(), String> {
        let Output::Item { format, key, value, .. } = output else { return Ok(()) };

        let edited =
            shared::add_item(file.text(), *format, key, value, &|name| self.value_of(name))
                .map_err(|error| error.to_string())?;

        self.take(file, edited);
        self.change(action, target, &part, secrets_of(output));
        self.own(target, part, print);

        Ok(())
    }

    /// Takes an item away when it is as Keela wrote it, and says whether it was.
    fn remove_item(&mut self, file: &mut Working<'_>, owned: &Owned) -> Result<bool, String> {
        let Part::Item { format, key, .. } = &owned.part else { return Ok(false) };

        let found = shared::items(file.text(), *format, key, self.salt);

        // Somebody made something else of the list, so nothing of Keela is in it.
        let index = found
            .ok()
            .and_then(|found| found.iter().position(|print| owned.prints.contains(print)));

        let Some(index) = index else {
            if file.text.is_some() {
                let why = format!(
                    "an item of `{}` is not as Keela wrote it any more, and stays yours",
                    key.join(".")
                );

                self.note(file.path, &why);
            }

            return Ok(false);
        };

        let text = shared::remove_item(file.text(), *format, key, index)
            .map_err(|error| error.to_string())?;

        file.text = Some(text);

        Ok(true)
    }

    /// Takes away what the setup no longer has, when it is as Keela wrote it.
    fn remove(&mut self, file: &mut Working<'_>, owned: &Owned) -> Result<(), String> {
        let Some(text) = file.text.clone() else { return Ok(()) };

        let failed = |error: shared::SharedError| error.to_string();

        let found = match &owned.part {
            Part::File { .. } => Some(shared::print_text(&text, self.salt)),

            Part::Section { name, .. } => shared::section(&text, name)
                .map_err(failed)?
                .map(|found| shared::print_text(found, self.salt)),

            // With something else on the way, the entry is gone.
            Part::Entry { format, key, .. } => {
                shared::entry(&text, *format, key, self.salt).ok().flatten()
            }

            Part::Item { .. } => None,
        };

        let Some(found) = found else { return Ok(()) };

        if !owned.prints.contains(&found) {
            self.note(file.path, &format!("{} was changed, and stays yours", named(&owned.part)));

            return Ok(());
        }

        file.text = match &owned.part {
            Part::File { .. } => None,

            Part::Section { name, .. } => {
                Some(shared::remove_section(&text, name).map_err(failed)?)
            }

            Part::Entry { format, key, .. } | Part::Item { format, key, .. } => {
                Some(shared::remove_entry(&text, *format, key).map_err(failed)?)
            }
        };

        self.change(Action::Remove, &owned.target, &owned.part, BTreeSet::new());

        Ok(())
    }

    /// Takes away what Keela made around its parts, once nothing is in there.
    fn clean(&self, file: &mut Working<'_>) -> Result<(), String> {
        let left: Vec<_> = self.plan.owned.iter().map(|owned| &owned.part).collect();
        let left: Vec<_> = left.into_iter().filter(|part| part.path() == file.path).collect();

        let is_needed = |made: &Vec<String>| {
            left.iter().any(|part| match part {
                Part::File { .. } | Part::Section { .. } => made.is_empty(),
                Part::Entry { key, .. } | Part::Item { key, .. } => key.starts_with(made),
            })
        };

        let Some(format) = format_of(&self.plan.owned, &self.plan.changes, file.path) else {
            // A text without a section and without anything else is of nobody.
            if file.made.contains(&Vec::new()) && !is_needed(&Vec::new()) {
                file.made.clear();

                if file.text().trim().is_empty() {
                    file.text = None;
                }
            }

            return Ok(());
        };

        for made in file.made.clone().into_iter().rev().filter(|made| !is_needed(made)) {
            file.made.remove(&made);

            let Some(text) = &file.text else { continue };

            let text =
                shared::remove_empty(text, format, &made).map_err(|error| error.to_string())?;

            match text {
                Some(_) if made.is_empty() => file.text = None,
                Some(text) => file.text = Some(text),

                None => {}
            }
        }

        Ok(())
    }

    fn compare_abilities(
        &mut self,
        wanted: &[Wanted],
        before: &[Able],
        is_mine: impl Fn(&str, &str) -> bool,
    ) {
        let (mut mine, others): (Vec<_>, Vec<_>) =
            before.iter().cloned().partition(|able| is_mine(&able.target, &able.source));

        self.plan.able = others;

        for Wanted { target, abilities, .. } in wanted {
            for ability in abilities {
                let old = mine.iter().position(|able| {
                    able.target == *target
                        && able.ability.kind == ability.kind
                        && able.ability.name == ability.name
                });

                let old = old.map(|old| mine.remove(old).ability.does);

                self.plan.able.push(Able {
                    target: target.clone(),
                    source: self.source.to_owned(),
                    ability: ability.clone(),
                });

                let action = match &old {
                    Some(old) if *old == ability.does => continue,
                    Some(_) => Action::Change,
                    None => Action::Add,
                };

                self.plan.abilities.push(AbilityChange {
                    action,
                    target: target.clone(),
                    ability: ability.clone(),
                    before: old,
                });
            }
        }

        self.plan.abilities.extend(mine.into_iter().map(|able| AbilityChange {
            action: Action::Remove,
            target: able.target,
            ability: able.ability,
            before: None,
        }));

        // Without a part of the setup, there is nothing that could do it.
        let owned = &self.plan.owned;

        self.plan.able.retain(|able| {
            owned.iter().any(|owned| owned.target == able.target && owned.source == able.source)
        });
    }

    /// Reads a file that is in the folder itself, and not somewhere a link leads.
    fn read(&self, path: &str) -> Result<Option<(String, bool)>, String> {
        let failed = |error: io::Error| format!("it cannot be read: {error}");
        let ends = path.match_indices('/').map(|(end, _)| end).chain([path.len()]);

        for end in ends {
            let here = &path[..end];

            let found = match self.folder.symlink_metadata(here) {
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                found => found.map_err(failed)?,
            };

            if found.is_symlink() {
                return Err(format!(
                    "{here} is a link, and Keela writes through none. Put the real thing there"
                ));
            }

            if end < path.len() && !found.is_dir() {
                return Err(format!("{here} is a file, and has to be a folder"));
            }

            if end == path.len() && !found.is_file() {
                return Err("it is no file. Move it away".to_owned());
            }
        }

        let file = self.folder.open(path).map_err(failed)?;
        let is_executable = is_executable(&file.metadata().map_err(failed)?);
        let mut bytes = Vec::new();

        file.take(MOST_BYTES + 1).read_to_end(&mut bytes).map_err(failed)?;

        if bytes.len() as u64 > MOST_BYTES {
            return Err("it is too large".to_owned());
        }

        let text = String::from_utf8(bytes).map_err(|_| "it is no text in UTF-8".to_owned())?;

        Ok(Some((text, is_executable)))
    }

    fn value_of(&self, name: &str) -> String {
        self.secrets.get(name).cloned().flatten().unwrap_or_default()
    }

    fn take(&self, file: &mut Working<'_>, edited: Edited) {
        self.made(file, Vec::new());
        file.made.extend(edited.made);
        file.text = Some(edited.text);
    }

    /// Remembers that a file is new. It has to be called before it gets a text.
    fn made(&self, file: &mut Working<'_>, whole: Vec<String>) {
        if file.text.is_none() {
            file.made.insert(whole);
        }
    }

    fn change(&mut self, action: Action, target: &str, part: &Part, secrets: BTreeSet<String>) {
        let (target, part) = (target.to_owned(), part.clone());

        self.plan.changes.push(Change { action, target, part, secrets });
    }

    fn own(&mut self, target: &str, part: Part, print: String) {
        self.plan.owned.push(Owned {
            target: target.to_owned(),
            source: self.source.to_owned(),
            part,
            prints: BTreeSet::from([print]),
        });
    }

    fn note(&mut self, path: &str, why: &str) {
        self.plan.notes.push(Note { path: path.to_owned(), why: why.to_owned() });
    }
}

impl Working<'_> {
    fn text(&self) -> &str {
        self.text.as_deref().unwrap_or_default()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Do(Action),
    Nothing,
    /// Somebody else put the same there, so it does not belong to Keela.
    Theirs,
}

/// What to do with one part. `is_right` is about everything that the checksum does not say.
fn step(
    found: Option<&str>,
    print: &str,
    old: Option<&Owned>,
    is_right: bool,
) -> Result<Step, String> {
    let Some(found) = found else { return Ok(Step::Do(Action::Add)) };

    let is_same = found == print && is_right;

    match old {
        Some(_) if is_same => Ok(Step::Nothing),
        Some(old) if old.prints.contains(found) => Ok(Step::Do(Action::Change)),

        Some(_) => {
            Err("it was changed since Keela wrote it. Move your changes into the setup, and \
                        then remove it here"
                .to_owned())
        }

        None if is_same => Ok(Step::Theirs),

        None => Err("it is there already, and Keela did not write it. Move it away, or export it \
                     into the setup"
            .to_owned()),
    }
}

/// Whether something of another setup and this one cannot both be there.
fn is_in_the_way(part: &Part, output: &Output) -> bool {
    if !part.path().eq_ignore_ascii_case(output.path()) {
        return false;
    }

    match (part, output) {
        (Part::Section { .. }, Output::Section { .. }) => false,

        (Part::Item { key, format, .. }, Output::Item { key: other, format: way, .. })
            if key == other =>
        {
            format != way
        }

        (
            Part::Entry { key, format, .. } | Part::Item { key, format, .. },
            Output::Entry { key: other, format: way, .. }
            | Output::Item { key: other, format: way, .. },
        ) => format != way || key.starts_with(other) || other.starts_with(key),

        _ => true,
    }
}

/// The format of a file that has entries.
fn format_of(owned: &[Owned], changes: &[Change], path: &str) -> Option<keela_target::Format> {
    let parts = owned.iter().map(|owned| &owned.part).chain(changes.iter().map(|one| &one.part));

    parts.filter(|part| part.path() == path).find_map(|part| match part {
        Part::Entry { format, .. } | Part::Item { format, .. } => Some(*format),
        _ => None,
    })
}

/// A part for people, without its path.
fn named(part: &Part) -> String {
    match part {
        Part::File { .. } => "it".to_owned(),
        Part::Section { name, .. } => format!("the section `{name}`"),
        Part::Entry { key, .. } | Part::Item { key, .. } => format!("`{}`", key.join(".")),
    }
}

fn secrets_of(output: &Output) -> BTreeSet<String> {
    fn collect(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Secret(parts) => found.extend(parts.iter().filter_map(|part| match part {
                TextPart::Secret(name) => Some(name.clone()),
                TextPart::Text(_) => None,
            })),

            Value::List(items) => items.iter().for_each(|item| collect(item, found)),
            Value::Map(entries) => entries.iter().for_each(|(_, value)| collect(value, found)),

            _ => {}
        }
    }

    let mut found = BTreeSet::new();

    if let Output::Entry { value, .. } | Output::Item { value, .. } = output {
        collect(value, &mut found);
    }

    found
}

#[cfg(unix)]
fn is_executable(found: &cap_std::fs::Metadata) -> bool {
    use cap_std::fs::PermissionsExt;

    found.permissions().mode() & 0o100 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &cap_std::fs::Metadata) -> bool {
    false
}
