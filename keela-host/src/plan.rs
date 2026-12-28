//! Works out what has to change so that a target has a setup, and changes nothing.
//!
//! Everything is done in memory first, so what is shown is what will be written.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use keela_target::{
    Ability, Command, Format, Hiding, Lock, Output, Undo, Value, is_in, is_inside, is_name,
    is_variable, record_in,
};

use crate::drift::{self, Beyond, Diff, Drift};
use crate::elsewhere::{Root, Seen, check};
use crate::exposed::{self, Exposed};
use crate::ownership::{Able, Beside, Known, Made, Owned, Ownership, Part, Undone, is_owned_by};
use crate::shared::{self, Edited};

/// Larger than any file of an agent, and small enough to work on in memory.
const MOST_BYTES: u64 = 16_000_000;

/// How long a secret is at least that is looked for in the words of a command. A shorter one is in many words.
const SHORTEST_SECRET: usize = 4;

/// What one target needs for a setup.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub target: String,
    /// The proposal has to be one that the description of its target allows.
    pub outputs: Vec<Output>,
    pub abilities: Vec<Ability>,
    /// The files that could hide the outputs, all in the scope of the folder.
    pub hiding: Vec<Hiding>,
    /// What the target locks while it changes one of the outputs, in the same scope.
    pub locks: Vec<Lock>,
    /// What is left to a person once the outputs are there.
    pub commands: Vec<Command>,
    /// The names of the secrets that the setup has for it, also when the outputs leave their values to the agent.
    pub secrets: BTreeSet<String>,
}

/// A setup that is about to go into a folder.
pub struct Request<'a> {
    pub root: &'a Path,
    /// Whether that is the home of a person, and not a project.
    pub is_home: bool,
    /// The file of the setup.
    pub source: &'a str,
    /// The name between the marks of a section.
    pub section: &'a str,
    pub wanted: &'a [Wanted],
    /// Only this target changes. Without it, a target that the setup no longer names loses its parts.
    pub only: Option<&'a str>,
    /// The names of the parts that become as the setup has them, although somebody changed them.
    pub overwrite: &'a BTreeSet<String>,
    /// Whether a secret has a value that could not be read.
    pub is_unread: &'a dyn Fn(&str) -> bool,
    /// Whether the whole setup goes away, so that an edit has nothing to agree with any more.
    pub is_end: bool,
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
    /// Whether Keela wrote it before, and somebody deleted it since.
    pub was_deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityChange {
    pub action: Action,
    pub target: String,
    pub ability: Ability,
    /// What it did until now.
    pub before: Option<String>,
    /// Whether an edit that stays leaves this open: what is new can be there already, and what goes away or
    /// is different can still do what it did.
    pub is_unsure: bool,
}

/// Something about one file that people have to know.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
    pub path: String,
    pub why: String,
}

/// Two files of which an agent reads only one, and at least one of them is of the setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hidden {
    pub target: String,
    /// What the agent does not read.
    pub path: String,
    /// What it reads instead.
    pub by: String,
    /// Whether the setup brings that one, so that the agent stops reading a file that was there before.
    pub is_new: bool,
    pub why: String,
    /// The setup that Keela wrote that file for, unless somebody else did.
    pub setup: Option<String>,
}

/// A command that is left to a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub target: String,
    /// Nothing, when it has the value of a secret in it.
    pub command: Option<Command>,
    /// Whether it takes back what a person did for a file that goes. Then it takes no edit along.
    pub is_undo: bool,
}

/// A file of this setup with a part of another one that is not as Keela wrote it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Elsewhere {
    pub path: String,
    /// The other setup.
    pub source: String,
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
    /// What somebody changed since Keela wrote it, also when it stays as it is.
    pub drift: Vec<Drift>,
    /// How many items that the setup has no more were changed, and stay. Nobody can say which ones.
    pub edited_items: usize,
    /// How many parts are there already as they have to be.
    pub unchanged: usize,
    /// What stays although one could think that it goes.
    pub notes: Vec<Note>,
    /// What the setup writes, and an agent does not read. It holds nothing up.
    pub hidden: Vec<Hidden>,
    /// The files with a secret that more people can get to. It holds nothing up.
    pub exposed: Vec<Exposed>,
    pub commands: Vec<Left>,
    /// What somebody changed of other setups, or of other targets, in the files of this one.
    pub elsewhere: BTreeSet<Elsewhere>,
    /// What has to be settled first. With one of these, nothing may be changed.
    pub conflicts: Vec<Note>,
    /// The secrets that have no value here. Until each has one, `files` is not what somebody needs.
    pub missing: BTreeSet<String>,
    /// Every file with a change, in the order of their paths.
    pub files: Vec<FileChange>,
    /// What Keela owns once all of this is done. It can be different although no file is, so it has to be
    /// written down in any case.
    pub owned: Vec<Owned>,
    pub made: BTreeSet<Made>,
    pub able: Vec<Able>,
    pub beside: Beside,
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

    let mut planner = Planner {
        folder: Root::open(request.root, ownership.elsewhere())?
            .of_home(request.is_home.then(|| request.root.to_owned())),
        source: request.source,
        section: request.section,
        is_only: request.only.is_some(),
        overwrite: request.overwrite,
        salt: ownership.salt(),
        secrets: BTreeMap::new(),
        used: used_secrets(ownership.able()),
        named: request.wanted.iter().flat_map(|wanted| wanted.secrets.clone()).collect(),
        remembered: ownership.beside().secrets,
        found: OnceCell::new(),
        ask: &value_of,
        is_unread: request.is_unread,
        shared: Vec::new(),
        held: Vec::new(),
        dropped: Vec::new(),
        is_end: request.is_end,
        plan: Plan {
            made: ownership.made().clone(),
            beside: ownership.beside(),
            ..Plan::default()
        },
    };

    for output in request.wanted.iter().flat_map(|wanted| &wanted.outputs) {
        planner.fill(output, &value_of);
    }

    // What a plugin says now takes the place of what it said before. Where it writes no more, the old lock is still held
    // while Keela's last part there goes.
    for wanted in request.wanted {
        for (path, locks) in &mut planner.plan.beside.locks {
            if wanted.outputs.iter().any(|output| output.path() == path) {
                locks.remove(&wanted.target);
            }
        }

        for Lock { path, lock, .. } in &wanted.locks {
            let locks = planner.plan.beside.locks.entry(path.clone()).or_default();

            locks.insert(wanted.target.clone(), lock.clone());
        }
    }

    let (mine, others) = planner.sides_of(ownership.owned(), request);

    planner.plan.owned.clone_from(&others);

    let mut paths: BTreeMap<&str, Sides<'_>> = BTreeMap::new();

    for owned in &mine {
        paths.entry(owned.part.path()).or_default().mine.push(owned);
    }

    for wanted in request.wanted {
        for output in &wanted.outputs {
            paths.entry(output.path()).or_default().wanted.push((&wanted.target, output));
        }
    }

    let gone: Vec<_> =
        paths.iter().filter(|(_, sides)| sides.wanted.is_empty()).map(|(path, _)| *path).collect();

    let elsewhere = ownership.elsewhere();
    let root = crate::permissions::real(request.root)?;
    let mut seen = Seen::default();

    for owned in &others {
        seen.note(&root, elsewhere, owned.part.path());
    }

    for (path, Sides { mine, wanted }) in paths {
        let is_right = match seen.note(&root, elsewhere, path) {
            None => check(&root, elsewhere, path),

            Some(same) => Err(format!(
                "it is the same file as {same}, because one of their folders is somewhere else"
            )),
        };

        let is_moved = |old: &&&str| !wanted.is_empty() && is_one_place(old, path);

        let compared = match gone.iter().find(is_moved) {
            Some(old) => Err(vec![format!(
                "Keela wrote {old} for this setup, and both cannot be there. Take the target `{}` out of \
                 the setup, apply that, and then add it again. When somebody changed {old}, move it away first",
                wanted[0].0
            )]),

            None => is_right
                .map_err(|why| vec![why])
                .and_then(|()| planner.compare(path, &mine, &wanted, &others)),
        };

        if let Err(whys) = compared {
            // Nothing happens to a file with something in the way.
            planner.plan.changes.retain(|change| change.part.path() != path);
            planner.hide_edits(path);

            // What is wrong with the whole file is so for each of its entries, and has to be said once.
            let mut said = BTreeSet::new();
            let whys = whys.into_iter().filter(|why| said.insert(why.clone()));

            let conflicts = whys.map(|why| Note { path: path.to_owned(), why });

            planner.plan.conflicts.extend(conflicts);
        }
    }

    planner.share(&mine);
    planner.compare_abilities(request.wanted, ownership.able(), is_mine);

    planner.look_elsewhere(request.wanted, &others);
    planner.remember_secrets(&others);
    planner.leave(request.wanted);
    planner.plan.hidden = planner.hidden(request.wanted);

    let mut plan = planner.plan;

    plan.exposed = exposed::exposed(request.root, ownership.elsewhere(), request.source, &plan);

    if plan.conflicts.is_empty() && !Ownership::is_possible(&plan.owned, &plan.made, &plan.able) {
        plan.conflicts.push(Note {
            path: request.source.to_owned(),
            why: "two targets or two setups need the same place in different ways".to_owned(),
        });
    }

    Ok(plan)
}

/// Whether there is a file, or a link in its place. It looks through no link, and into no file.
fn is_there(folder: &Root, path: &str) -> bool {
    folder.above(path).all(|at| folder.symlink_metadata(at).is_ok_and(|found| found.is_dir()))
        && match folder.symlink_metadata(path) {
            Ok(found) => !found.is_dir(),
            // Nobody can say so, and a warning too much is better than one that is missing.
            Err(error) => error.kind() != ErrorKind::NotFound,
        }
}

/// Both sides of one file.
#[derive(Default)]
struct Sides<'a> {
    /// What this setup has there already.
    mine: Vec<&'a Owned>,
    /// What it needs there, with the target of each.
    wanted: Vec<(&'a str, &'a Output)>,
}

/// What Keela can find out of the secrets that others use, or that no setup has any more.
#[derive(Default)]
struct Found {
    values: Vec<String>,
    /// Whether one could be in any line, because its value is not to be had.
    is_any_unread: bool,
    /// Whether that is so because a password manager did not answer.
    is_any_locked: bool,
}

struct Planner<'a> {
    folder: Root,
    source: &'a str,
    section: &'a str,
    /// Whether the other targets of the setup are left alone.
    is_only: bool,
    overwrite: &'a BTreeSet<String>,
    salt: &'a str,
    /// The values of the secrets that somebody needs. One without a value has none here.
    secrets: BTreeMap<String, Option<String>>,
    /// The secrets that setups here already use, also when their source is gone. Some can be other variables.
    used: BTreeSet<String>,
    /// The secrets that this setup has, also those of which only the name is written.
    named: BTreeSet<String>,
    /// The secrets that Keela remembers, also those that no setup has any more.
    remembered: BTreeSet<Known>,
    /// Their values, once something is about to be shown. A password manager can ask a person for each.
    found: OnceCell<Found>,
    ask: &'a dyn Fn(&str) -> Option<String>,
    is_unread: &'a dyn Fn(&str) -> bool,
    /// The targets that need a part which another one of the setup has.
    shared: Vec<(&'a Output, &'a str)>,
    /// The parts that stay as somebody made them, and that the setup still has.
    held: Vec<Held>,
    /// The edited ones that the setup has no more. They stay.
    dropped: Vec<Owned>,
    /// Whether those belong to whoever made them from now on. Otherwise Keela names them each time.
    is_end: bool,
    plan: Plan,
}

/// A part that stays as somebody made it.
struct Held {
    part: Part,
    /// Whether the setup has something else for it by now.
    is_behind: bool,
}

/// A file while it is worked on.
struct Working<'p> {
    path: &'p str,
    text: Option<String>,
    is_executable: bool,
    made: BTreeSet<Vec<String>>,
}

/// An item that is not there yet.
struct NewItem<'w> {
    action: Action,
    target: &'w str,
    output: &'w Output,
    part: Part,
    print: String,
    was_deleted: bool,
}

/// A place that something is in, or will be.
struct Need<'k> {
    /// A text has no format.
    format: Option<Format>,
    key: &'k [String],
    is_item: bool,
}

impl<'w> Planner<'w> {
    /// What this plan is about, and everything else. A part that another target still needs is only
    /// about this one while this one needs it as it is.
    fn sides_of(&self, all: &[Owned], request: &Request<'_>) -> (Vec<Owned>, Vec<Owned>) {
        let (mut mine, mut others) = (Vec::new(), Vec::new());

        for one in all {
            let mut one = one.clone();

            let Some(only) = request.only.filter(|_| one.source == request.source) else {
                if one.source == request.source { &mut mine } else { &mut others }.push(one);

                continue;
            };

            let mut wanted = request.wanted.iter().flat_map(|wanted| &wanted.outputs);

            let is_wanted =
                wanted.any(|output| self.is_same(&one, output) && self.can_share(output));

            // Whoever has it, this target needs it, so it has to be there and right.
            if is_wanted {
                mine.push(one);
            } else if one.target != only {
                one.shared_with.remove(only);
                others.push(one);
            } else if let Some(next) = one.shared_with.pop_first() {
                one.target = next;
                others.push(one);
            } else {
                mine.push(one);
            }
        }

        (mine, others)
    }

    /// Whether a file has the rights that this needs. They are not in the checksum of a file, and
    /// changing them would change them for everybody.
    fn can_share(&self, output: &Output) -> bool {
        match output {
            Output::File { path, is_executable, .. } if cfg!(unix) => {
                let found = read_in(&self.folder, path).ok().flatten();

                found.is_none_or(|(_, found)| found == *is_executable)
            }

            _ => true,
        }
    }

    /// Writes down who else needs a part. When only one target changes, the others keep theirs.
    fn share(&mut self, mine: &[Owned]) {
        let mut owned = std::mem::take(&mut self.plan.owned);

        for one in owned.iter_mut().filter(|one| one.source == self.source) {
            let old = mine.iter().find(|old| {
                self.is_only && old.part == one.part && !old.prints.is_disjoint(&one.prints)
            });

            if let Some(old) = old {
                let now = std::mem::replace(&mut one.target, old.target.clone());

                one.shared_with.extend(old.shared_with.iter().cloned().chain([now]));
            }

            let is_held = self.held.iter().any(|held| held.part == one.part);

            let now = self.shared.iter().filter(|(output, _)| {
                self.is_same(one, output) || (is_held && one.part == self.part_of(output))
            });

            let now: Vec<_> = now.map(|(_, target)| (*target).to_owned()).collect();

            one.shared_with.extend(now);
            one.shared_with.remove(&one.target);
        }

        self.plan.owned = owned;
    }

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

    /// Everything about one file. An error is all that is in the way there.
    ///
    /// What is old goes away first, then what Keela made around it, and only then comes what is new. So
    /// nothing that Keela wrote itself is ever in the way.
    fn compare(
        &mut self,
        path: &str,
        mine: &[&Owned],
        wanted: &[(&'w str, &'w Output)],
        others: &[Owned],
    ) -> Result<(), Vec<String>> {
        // Each was checked before, and this is the last place where one can still do no harm.
        if !is_inside(path) {
            return Err(vec!["it leads out of the folder, so nothing goes there".to_owned()]);
        }

        if let Some(name) = self.unclear_name(mine) {
            return Err(vec![format!(
                "`{name}` is the name of more than one part there, so nobody can say which one to overwrite. \
                 Change it back by hand, or take it out of the setup"
            )]);
        }

        let others: Vec<_> = others.iter().filter(|other| other.part.path() == path).collect();

        let (text, is_executable) = match read_in(&self.folder, path).map_err(|why| vec![why])? {
            Some((text, is_executable)) => (Some(text), is_executable),
            None => (None, false),
        };

        // One look finds everything in the way, so that nobody has to plan again after each step.
        let (mut wanted, mut whys) = self.settle(path, wanted, &others);

        let before = text.clone();
        let was_executable = is_executable;
        let listed = self.plan.changes.len();

        // Without the file, nothing that was made in it is there.
        let made = self.plan.made.iter().filter(|made| made.path == path && text.is_some());
        let made = made.map(|made| made.key.clone()).collect();
        let mut file = Working { path, text, is_executable, made };

        let (items, rest): (Vec<_>, Vec<_>) =
            mine.iter().copied().partition(|owned| matches!(owned.part, Part::Item { .. }));

        let (kept, mut gone): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .partition(|owned| wanted.iter().any(|(_, output)| self.is_for(&owned.part, output)));

        let mut removed = Vec::new();

        // First, because an item of Keela's own entry is not one that somebody else put there.
        for owned in &gone {
            match self.remove(&mut file, owned) {
                Ok(false) => {}

                Ok(true) => {
                    removed.push(&owned.part);
                    self.change(Action::Remove, &owned.target, &owned.part, BTreeSet::new());
                    continue;
                }

                Err(why) => {
                    whys.push(why);
                    continue;
                }
            }

            let is_left = self.dropped.iter().any(|left| left.part == owned.part);
            let is_over = |output: &Output| is_in_the_way(&owned.part, &self.part_of(output));

            if is_left && wanted.iter().any(|(_, output)| is_over(output)) {
                let name = owned.part.name();

                whys.push(format!(
                    "somebody changed it, and the setup has something new for the same place. Move the edit \
                     away, or add `--overwrite` with `{name}` to remove it"
                ));

                // The edit would be in their way once more, as something that Keela did not write.
                wanted.retain(|(_, output)| !is_over(output));
            }
        }

        let (mut new, old) = self.compare_items(&file, items, &wanted);

        for owned in &old {
            match self.remove(&mut file, owned) {
                Ok(true) => removed.push(&owned.part),
                Ok(false) => continue,

                Err(why) => {
                    whys.push(why);
                    continue;
                }
            }

            // One that takes its place is a change for people, and not two.
            let next = new.iter_mut().find(|new| {
                new.action == Action::Add
                    && !new.was_deleted
                    && new.part == owned.part
                    && new.target == owned.target
            });

            match next {
                Some(next) => next.action = Action::Change,
                None => self.change(Action::Remove, &owned.target, &owned.part, BTreeSet::new()),
            }
        }

        gone.extend(old);

        let coming: Vec<_> = wanted.iter().map(|(_, output)| self.part_of(output)).collect();
        let staying = self.plan.owned.iter().filter(|owned| owned.part.path() == path);

        let staying: Vec<_> =
            staying.chain(kept.iter().copied()).map(|one| one.part.clone()).collect();

        let was_there: Vec<_> = mine.iter().chain(&others).map(|owned| &owned.part).collect();

        // What Keela still knows is not theirs yet.
        let is_theirs = |owned: &&Owned| !self.plan.owned.contains(owned);
        let edited = self.dropped.iter().filter(is_theirs);
        let edited: Vec<_> = edited.map(|owned| owned.part.clone()).collect();
        let past = Past { edited: &edited, removed: &removed };

        let mut records = Vec::new();

        match clean(&mut file, &was_there, staying.iter().chain(&coming), &past) {
            Ok(gone) => records.extend(gone),
            Err(why) => whys.push(why),
        }

        for item in new {
            if let Err(why) = self.add_item(&mut file, item) {
                whys.push(why);
            }
        }

        for (target, output) in &wanted {
            let old = kept.iter().find(|owned| self.is_for(&owned.part, output)).copied();

            let done = match output {
                Output::File { text, is_executable, .. } => {
                    self.whole(&mut file, target, text, *is_executable, old)
                }

                Output::Section { text, .. } => self.part_of_text(&mut file, target, text, old),
                Output::Entry { .. } => self.entry(&mut file, target, output, old),

                Output::Item { .. } => Ok(()),
            };

            if let Err(why) = done {
                whys.push(why);
            }
        }

        if !whys.is_empty() {
            return Err(whys);
        }

        // Something of somebody else can be where a part of Keela was about to go.
        let owned = self.plan.owned.iter().map(|owned| &owned.part);
        let owned: Vec<_> = owned.filter(|part| part.path() == path).collect();

        let now: Vec<_> = owned.iter().copied().chain(&coming).collect();
        let known = if now.is_empty() { &was_there } else { &now };

        // What the setup wants is there already, and from somebody else, so the record around it is theirs, too.
        file.made.retain(|made| {
            !is_record(made)
                || owned.iter().any(|part| is_under(part, made))
                || !coming.iter().any(|part| is_under(part, made))
        });

        records.extend(
            clean(&mut file, known, owned.iter().copied(), &past).map_err(|why| vec![why])?,
        );

        let is_shared = owned.iter().any(|part| !matches!(part, Part::File { .. }));

        self.name_records(path, &records);

        self.end(&mut file, before.as_deref(), is_shared);

        self.plan.made.retain(|made| made.path != path);

        let made = file.made.into_iter().map(|key| Made { path: path.to_owned(), key });

        self.plan.made.extend(made);

        if file.text != before || (file.text.is_some() && file.is_executable != was_executable) {
            // Somebody took the part away, and only what Keela made around it is left to go.
            if let Some(owned) = gone.first().filter(|_| self.plan.changes.len() == listed) {
                self.change(Action::Remove, &owned.target, &owned.part, BTreeSet::new());
            }

            self.plan.files.push(FileChange {
                path: path.to_owned(),
                before,
                after: file.text,
                is_executable: file.is_executable,
            });
        }

        Ok(())
    }

    /// Remembers that the last line of a file had no end, and takes the end away again with the last part
    /// of Keela. When somebody changed anything else in the file, the end can be theirs, and stays.
    fn end(&mut self, file: &mut Working<'_>, before: Option<&str>, is_shared: bool) {
        let old = self.plan.beside.unended.remove(file.path);

        let (Some(before), Some(text)) = (before, &file.text) else { return };

        let ended = text.strip_suffix('\n');

        if is_shared {
            let is_new = !before.is_empty() && !before.ends_with('\n') && ended.is_some();
            let print = old.or_else(|| is_new.then(|| shared::print_text(before, self.salt)));

            self.plan.beside.unended.extend(print.map(|print| (file.path.to_owned(), print)));

            return;
        }

        let ended = ended.map(|text| text.strip_suffix('\r').unwrap_or(text));

        // Whoever took the parts away by hand chose the end, too.
        if let Some(ended) = ended
            && text != before
            && old == Some(shared::print_text(ended, self.salt))
        {
            file.text = Some(ended.to_owned());
        }
    }

    /// A name that somebody wants to overwrite and that two parts have: a dot can also be in a key.
    fn unclear_name(&self, mine: &[&Owned]) -> Option<String> {
        let mut parts: BTreeMap<String, &Part> = BTreeMap::new();

        for owned in mine {
            let name = owned.part.name();

            if !self.overwrite.contains(&name) {
                continue;
            }

            if parts.get(&name).is_some_and(|part| **part != owned.part) {
                return Some(name);
            }

            parts.insert(name, &owned.part);
        }

        None
    }

    /// Leaves each part with one target, and finds what cannot be there together. That is left out, with the
    /// reason for each.
    fn settle(
        &mut self,
        path: &str,
        wanted: &[(&'w str, &'w Output)],
        others: &[&Owned],
    ) -> (Vec<(&'w str, &'w Output)>, Vec<String>) {
        let mut settled: Vec<(&str, &Output)> = Vec::new();
        let mut whys = Vec::new();

        for (target, output) in wanted {
            let same = settled.iter().find(|(_, other)| self.is_equal(other, output));

            if let Some((other, _)) = same {
                if other != target {
                    self.shared.push((*output, *target));
                    self.note(path, &format!("`{other}` and `{target}` share a part of it"));
                }

                continue;
            }

            let part = self.part_of(output);

            let taken = others.iter().find(|other| {
                let is_item = matches!(output, Output::Item { .. });

                is_in_the_way(&other.part, &part) || is_item && self.is_same(other, output)
            });

            if let Some(other) = taken {
                let what = key_of(&part).map_or_else(|| "it".to_owned(), |key| format!("`{key}`"));

                whys.push(if other.source == self.source {
                    format!(
                        "this setup has {what} for `{}` already. Plan both together",
                        other.target
                    )
                } else {
                    format!(
                        "the setup {} has {what} for `{}` already. Remove it there first. When it is \
                         gone there, somebody changed it, and `keela plan` with that setup says what to do",
                        other.source, other.target
                    )
                });

                continue;
            }

            if let Some((other, _)) =
                settled.iter().find(|(_, other)| is_in_the_way(&self.part_of(other), &part))
            {
                let what = key_of(&part).map_or_else(String::new, |key| format!("`{key}`: "));

                whys.push(format!(
                    "{what}`{other}` and `{target}` need something else in the same place. Give this to only \
                     one of them"
                ));

                continue;
            }

            settled.push((*target, *output));
        }

        (settled, whys)
    }

    /// Where something goes.
    fn part_of(&self, output: &Output) -> Part {
        match output {
            Output::File { path, .. } => Part::File { path: path.clone() },

            Output::Section { path, .. } => {
                Part::Section { path: path.clone(), name: self.section.to_owned() }
            }

            Output::Entry { path, format, key, .. } => {
                Part::Entry { path: path.clone(), format: *format, key: key.clone() }
            }

            Output::Item { path, format, key, .. } => {
                Part::Item { path: path.clone(), format: *format, key: key.clone() }
            }
        }
    }

    /// Whether something is what Keela wrote already.
    fn is_same(&self, owned: &Owned, output: &Output) -> bool {
        owned.part == self.part_of(output) && owned.prints.contains(&self.print_of(output))
    }

    /// Whether two targets need the same, however their plugins write it.
    fn is_equal(&self, one: &Output, other: &Output) -> bool {
        one == other
            || matches!(one, Output::Entry { .. } | Output::Item { .. })
                && self.part_of(one) == self.part_of(other)
                && self.print_of(one) == self.print_of(other)
    }

    fn print_of(&self, output: &Output) -> String {
        match output {
            Output::File { text, .. } => shared::print_text(text, self.salt),
            Output::Section { text, .. } => shared::print_section(text, self.salt),

            Output::Entry { format, value, .. } | Output::Item { format, value, .. } => {
                shared::print(*format, value, &|name| self.value_of(name), self.salt)
            }
        }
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

    /// Whether a target of this setup has a part, alone or with others.
    fn is_of(&self, one: &Owned, target: &str) -> bool {
        one.source == self.source && (one.target == target || one.shared_with.contains(target))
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

        let is_same = found.as_ref() == Some(&print);
        let step = step(found.as_deref(), &print, old, is_right);

        if step == Step::InTheWay && is_same {
            return Err("it is there already with the same text, and only its rights are different. Remove \
                        it, and Keela writes it"
                .to_owned());
        }

        let step = self.choose(step, target, &part, old, &print, |planner| {
            Diff::of_text(file.text(), Some(text), &planner.values())
        });

        if step == Step::InTheWay {
            return Err(NOT_KEELAS.to_owned());
        }

        if step == Step::Theirs {
            self.note(file.path, "it is there already as the setup needs it, and stays yours");

            return Ok(());
        }

        if let Step::Do(action) = step {
            file.text = Some(text.to_owned());
            file.is_executable = is_executable;
            self.write(action, target, &part, BTreeSet::new(), old.is_some());
        } else if step == Step::Nothing {
            self.plan.unchanged += 1;
        } else {
            return Ok(());
        }

        self.own(target, part, print, BTreeSet::new());

        Ok(())
    }

    fn part_of_text(
        &mut self,
        file: &mut Working<'_>,
        target: &str,
        text: &str,
        old: Option<&Owned>,
    ) -> Result<(), String> {
        if !is_name(self.section) {
            return Err(format!(
                "the name of the setup, `{}`, cannot mark its section. Give its file a name of at most 64 \
                 letters, digits, `-`, and `_`",
                self.section
            ));
        }

        let print = shared::print_section(text, self.salt);
        let part = Part::Section { path: file.path.to_owned(), name: self.section.to_owned() };

        let before = file.text.clone().unwrap_or_default();
        let inside = shared::section(&before, self.section).map_err(|error| error.to_string())?;
        let found = inside.map(|inside| shared::print_text(inside, self.salt));

        let step = step(found.as_deref(), &print, old, true);

        let step = self.choose(step, target, &part, old, &print, |planner| {
            let wanted = format!("{}\n", text.trim_end());

            Diff::of_text(inside.unwrap_or_default(), Some(&wanted), &planner.values())
        });

        if step == Step::InTheWay {
            return Err(NOT_KEELAS.to_owned());
        }

        if step == Step::Theirs {
            self.note(file.path, "its section is there already, and stays yours");

            return Ok(());
        }

        if let Step::Do(action) = step {
            let after = shared::put_section(&before, self.section, text);

            self.made(file, Vec::new());
            file.text = Some(after.map_err(|error| error.to_string())?);
            self.write(action, target, &part, BTreeSet::new(), old.is_some());
        } else if step == Step::Nothing {
            self.plan.unchanged += 1;
        } else {
            return Ok(());
        }

        self.own(target, part, print, BTreeSet::new());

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

        let print = self.print_of(output);
        let before = file.text.clone().unwrap_or_default();
        let part = Part::Entry { path: path.clone(), format: *format, key: key.clone() };

        let found =
            shared::entry(&before, *format, key, self.salt).map_err(|error| error.to_string())?;

        let secrets = secrets_of(output);
        let places = places_of(value);
        let is_known = secrets.is_disjoint(&self.plan.missing);

        let step = step(found.as_deref(), &print, old, is_known);

        if step == Step::InTheWay {
            let tree = shared::tree(&before, *format).ok();
            let found = tree.as_ref().and_then(|tree| tree.at(key).ok().flatten());
            let fill = |name: &str| self.value_of(name);

            let why = found.map_or_else(
                || NOT_KEELAS.to_owned(),
                |found| {
                    Beyond::new(key, found, (*format, value), &fill, &self.values()).why(&secrets)
                },
            );

            return Err(format!("`{}`: {why}", key.join(".")));
        }

        let step = self.choose(step, target, &part, old, &print, |planner| {
            // Nobody can say where a secret is that the setup has no more.
            let is_known = is_known && old.is_some_and(|old| old.secrets.is_subset(&places));
            let wanted = drift::Wanted { format: *format, value, places: &places, is_known };

            planner.diff_of_entry(&before, *format, key, Some(wanted))
        });

        if step == Step::Theirs {
            let why = format!("`{}` is there already, and stays yours", key.join("."));

            self.note(file.path, &why);

            return Ok(());
        }

        if let Step::Do(action) = step {
            let edited =
                shared::put_entry(&before, *format, key, value, &|name| self.value_of(name))
                    .map_err(|error| error.to_string())?;

            self.take(file, edited);
            self.write(action, target, &part, secrets, old.is_some());
        } else if step == Step::Nothing {
            self.plan.unchanged += 1;
        } else {
            return Ok(());
        }

        self.own(target, part, print, places);

        Ok(())
    }

    /// Says what somebody changed, and what happens with it: nothing, as long as nobody chose otherwise.
    fn choose(
        &mut self,
        step: Step,
        target: &str,
        part: &Part,
        old: Option<&Owned>,
        print: &str,
        diff: impl FnOnce(&Self) -> Diff,
    ) -> Step {
        let Some(old) = old.filter(|_| step == Step::Drifted) else { return step };

        let diff = diff(self);

        if self.drift(target, part, Action::Change, diff) {
            return Step::Do(Action::Change);
        }

        self.hold(target, old, print);

        Step::Held
    }

    /// Writes down that a part is not as Keela wrote it, and says whether somebody chose to overwrite it.
    fn drift(&mut self, target: &str, part: &Part, action: Action, diff: Diff) -> bool {
        let is_overwritten = self.overwrite.contains(&part.name());

        self.plan.drift.push(Drift {
            target: target.to_owned(),
            part: part.clone(),
            action,
            is_overwritten,
            diff,
        });

        is_overwritten
    }

    /// Leaves a part as it is. Keela still knows what it wrote there, so the next plan says the same.
    fn hold(&mut self, target: &str, old: &Owned, print: &str) {
        self.held.push(Held { part: old.part.clone(), is_behind: !old.prints.contains(print) });

        self.plan.owned.push(Owned {
            target: target.to_owned(),
            shared_with: BTreeSet::new(),
            ..old.clone()
        });
    }

    fn diff_of_entry(
        &self,
        text: &str,
        format: Format,
        key: &[String],
        wanted: Option<drift::Wanted<'_>>,
    ) -> Diff {
        let tree = shared::tree(text, format).ok();
        let found = tree.as_ref().and_then(|tree| tree.at(key).ok().flatten());
        let fill = |name: &str| self.value_of(name);

        found
            .map(|found| Diff::of_entry(key, found, wanted, &fill, &self.values()))
            .unwrap_or_default()
    }

    /// Finds the items that are missing, and the ones that have to go. Items have no names, so the ones of
    /// Keela are found by what they say.
    fn compare_items<'o>(
        &mut self,
        file: &Working<'_>,
        mut old: Vec<&'o Owned>,
        wanted: &[(&'w str, &'w Output)],
    ) -> (Vec<NewItem<'w>>, Vec<&'o Owned>) {
        let mut new = Vec::new();

        let written = self.plan.owned.iter().chain(old.iter().copied());
        let written = written.filter(|owned| owned.part.path() == file.path);
        let written = written.flat_map(|owned| owned.prints.iter().cloned());

        let coming = wanted.iter().map(|(_, output)| self.print_of(output));
        let known: BTreeSet<_> = written.chain(coming).collect();

        for (target, output) in wanted {
            let Output::Item { format, key, value, .. } = output else { continue };

            let part = self.part_of(output);
            let print = self.print_of(output);
            let is_known = secrets_of(output).is_disjoint(&self.plan.missing);

            // Something else can be there that goes away first. If not, adding the item says so.
            let found = shared::items(file.text(), *format, key, self.salt).unwrap_or_default();

            let is_there = is_known && found.contains(&print);

            let same = old.iter().position(|owned| self.is_same(owned, output));

            let item = |part, print, was_deleted| NewItem {
                action: Action::Add,
                target,
                output,
                part,
                print,
                was_deleted,
            };

            match same {
                Some(same) if is_there => {
                    old.remove(same);
                    self.plan.unchanged += 1;
                    self.own(target, part, print, places_of(value));
                }

                _ if is_there => {
                    let why =
                        format!("an item of `{}` is there already, and stays yours", key.join("."));

                    self.note(file.path, &why);
                }

                // Another one that nobody knows can be this one with a change, and then both would be there.
                Some(same) if found.iter().any(|found| !known.contains(found)) => {
                    let old = old.remove(same);
                    let diff = Diff::of_item(key, *format, value, &self.values());

                    if self.drift(target, &part, Action::Add, diff) {
                        new.push(item(part, print, false));
                    } else {
                        self.hold(target, old, &print);
                    }
                }

                Some(same) => {
                    old.remove(same);
                    new.push(item(part, print, true));
                }

                None => new.push(item(part, print, false)),
            }
        }

        (new, old)
    }

    fn add_item(&mut self, file: &mut Working<'_>, item: NewItem<'_>) -> Result<(), String> {
        let NewItem { action, target, output, part, print, was_deleted } = item;
        let Output::Item { format, key, value, .. } = output else { return Ok(()) };

        let edited =
            shared::add_item(file.text(), *format, key, value, &|name| self.value_of(name))
                .map_err(|error| error.to_string())?;

        self.take(file, edited);
        self.write(action, target, &part, secrets_of(output), was_deleted);
        self.own(target, part, print, places_of(value));

        Ok(())
    }

    /// Takes away what the setup no longer has, and says whether it did. What somebody changed stays, as
    /// long as nobody chose otherwise.
    fn remove(&mut self, file: &mut Working<'_>, owned: &Owned) -> Result<bool, String> {
        let Some(text) = file.text.clone() else { return Ok(false) };

        let failed = |error: shared::SharedError| error.to_string();

        let after = match &owned.part {
            Part::File { .. } => {
                let print = shared::print_text(&text, self.salt);

                self.may_remove(owned, &print, |_| Diff::unseen(&text)).then_some(None)
            }

            Part::Section { name, .. } => {
                let Some(found) = shared::section(&text, name).map_err(failed)? else {
                    return Ok(false);
                };

                let print = shared::print_text(found, self.salt);

                let may_remove = self.may_remove(owned, &print, |_| Diff::unseen(found));

                may_remove
                    .then(|| shared::remove_section(&text, name).map(Some))
                    .transpose()
                    .map_err(failed)?
            }

            // With something else on the way, the entry is gone.
            Part::Entry { format, key, .. } => {
                let print = match shared::entry(&text, *format, key, self.salt) {
                    Err(error @ shared::SharedError::Twice(_)) => return Err(failed(error)),
                    print => print.ok().flatten(),
                };

                let Some(print) = print else { return Ok(false) };

                let may_remove = self.may_remove(owned, &print, |planner| {
                    planner.diff_of_entry(&text, *format, key, None)
                });

                may_remove
                    .then(|| shared::remove_entry(&text, *format, key).map(Some))
                    .transpose()
                    .map_err(failed)?
            }

            // Somebody can have made something else of the list, and then nothing of Keela is in it. An item
            // has no name, so nobody can say which one it was, and choose to remove that.
            Part::Item { format, key, .. } => {
                let found = shared::items(&text, *format, key, self.salt).unwrap_or_default();
                let place = found.iter().position(|print| owned.prints.contains(print));

                if place.is_none() {
                    let why = format!(
                        "an item of `{}` is not as Keela wrote it, and stays yours",
                        key.join(".")
                    );

                    self.note(file.path, &why);
                }

                if place.is_none() && !found.is_empty() {
                    self.dropped.push(owned.clone());
                    self.plan.edited_items += 1;
                }

                place
                    .map(|index| shared::remove_item(&text, *format, key, index).map(Some))
                    .transpose()
                    .map_err(failed)?
            }
        };

        let Some(after) = after else { return Ok(false) };

        file.text = after;

        Ok(true)
    }

    /// Whether a part can go away: it is as Keela wrote it, or somebody chose that.
    fn may_remove(
        &mut self,
        owned: &Owned,
        print: &String,
        diff: impl FnOnce(&Self) -> Diff,
    ) -> bool {
        if owned.prints.contains(print) {
            return true;
        }

        let diff = diff(self);
        let may_remove = self.drift(&owned.target, &owned.part, Action::Remove, diff);

        if !may_remove {
            self.dropped.push(owned.clone());

            // It is still known what Keela wrote there, so the next plan says the same.
            if !self.is_end {
                self.plan.owned.push(owned.clone());
            }
        }

        may_remove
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
            // With everything there already, the setup gives this target nothing.
            // While something is in the way, nobody knows.
            let has_part = !self.plan.conflicts.is_empty()
                || self.plan.owned.iter().any(|one| self.is_of(one, target));

            if !has_part {
                continue;
            }

            let is_behind = self.is_behind(target);
            let is_written = self.is_written(target);

            for ability in abilities {
                let old = mine.iter().position(|able| {
                    able.target == *target
                        && able.ability.kind == ability.kind
                        && able.ability.name == ability.name
                });

                let old = old.map(|old| mine.remove(old));
                let same = old.as_ref().filter(|old| old.ability.does == ability.does);

                // Nobody knows which part brings it, so it can come with each one that is written.
                let is_known =
                    same.is_some_and(|same| !same.is_waiting || (is_behind && !is_written));

                self.plan.able.push(Able {
                    target: target.clone(),
                    source: self.source.to_owned(),
                    ability: ability.clone(),
                    is_waiting: if is_known {
                        same.is_some_and(|same| same.is_waiting)
                    } else {
                        is_behind
                    },
                });

                if is_known {
                    continue;
                }

                let is_again = same.is_some();
                let before = old.filter(|_| !is_again).map(|old| old.ability.does);

                self.plan.abilities.push(AbilityChange {
                    action: if before.is_some() { Action::Change } else { Action::Add },
                    target: target.clone(),
                    ability: ability.clone(),
                    is_unsure: is_again || (before.is_some() && self.is_left(target)),
                    before,
                });
            }
        }

        for able in mine {
            self.plan.abilities.push(AbilityChange {
                action: Action::Remove,
                is_unsure: self.is_left(&able.target),
                target: able.target,
                ability: able.ability,
                before: None,
            });
        }

        // Without a part of the setup, there is nothing that could do it.
        let owned = &self.plan.owned;

        self.plan.able.retain(|able| {
            owned.iter().any(|one| {
                one.source == able.source
                    && (one.target == able.target || one.shared_with.contains(&able.target))
            })
        });
    }

    /// Whether a part of a target stays although the setup has something else for it.
    fn is_behind(&self, target: &str) -> bool {
        let is_behind =
            |one: &Owned| self.held.iter().any(|held| held.is_behind && held.part == one.part);

        self.plan.owned.iter().any(|one| self.is_of(one, target) && is_behind(one))
    }

    /// Whether an old part of a target is still there, as somebody changed it.
    fn is_left(&self, target: &str) -> bool {
        self.is_behind(target) || self.dropped.iter().any(|one| self.is_of(one, target))
    }

    /// Whether a target gets something new or different.
    fn is_written(&self, target: &str) -> bool {
        let is_written = |one: &Owned| {
            let mut changes = self.plan.changes.iter();

            changes.any(|change| change.action != Action::Remove && change.part == one.part)
        };

        self.plan.owned.iter().any(|one| self.is_of(one, target) && is_written(one))
    }

    fn value_of(&self, name: &str) -> String {
        self.secrets.get(name).cloned().flatten().unwrap_or_default()
    }

    /// The values of the secrets, so that none of them is shown in what somebody changed.
    fn values(&self) -> Vec<&str> {
        // Every line has an empty text, and a value that nobody can read can be in any line.
        let unread = self.found().is_any_unread.then_some("");

        self.known_values().chain(unread).collect()
    }

    fn known_values(&self) -> impl Iterator<Item = &str> {
        self.secrets.values().flatten().chain(&self.found().values).map(String::as_str)
    }

    fn found(&self) -> &Found {
        self.found.get_or_init(|| {
            let mine = self.secrets.iter().filter(|(_, value)| value.is_none());
            let remembered = self.remembered.iter().map(|secret| &secret.name);

            let names = self.used.iter().chain(&self.named).chain(remembered);
            let names = names.chain(mine.map(|(name, _)| name)).collect::<BTreeSet<_>>();

            // Many people never set a variable that only the agent reads, and they still want to see their edits.
            let is_written = |name: &str| {
                self.remembered.iter().any(|secret| secret.is_written && secret.name == name)
            };

            let mut found = Found::default();

            for name in names {
                if let Some(value) = (self.ask)(name).filter(|value| !value.is_empty()) {
                    found.values.push(value);
                    continue;
                }

                let is_locked = (self.is_unread)(name);

                found.is_any_locked |= is_locked;
                found.is_any_unread |= is_locked || is_written(name);
            }

            found
        })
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

        self.plan.changes.push(Change { action, target, part, secrets, was_deleted: false });
    }

    /// Something that goes into a file. What Keela wrote there before and has to add again was deleted.
    fn write(
        &mut self,
        action: Action,
        target: &str,
        part: &Part,
        secrets: BTreeSet<String>,
        was_there: bool,
    ) {
        self.change(action, target, part, secrets);

        if let Some(change) = self.plan.changes.last_mut() {
            change.was_deleted = was_there && action == Action::Add;
        }
    }

    fn own(&mut self, target: &str, part: Part, print: String, secrets: BTreeSet<Vec<String>>) {
        self.plan.owned.push(Owned {
            target: target.to_owned(),
            source: self.source.to_owned(),
            part,
            prints: BTreeSet::from([print]),
            shared_with: BTreeSet::new(),
            secrets,
        });
    }

    /// Takes the edits of a file out that has something in the way, and says that they are there.
    fn hide_edits(&mut self, path: &str) {
        let is_here = |drift: &Drift| drift.part.path() == path;
        let is_theirs = |drift: &Drift| self.is_end && drift.action == Action::Remove;
        let is_edit = |drift: &&Drift| is_here(drift) && !is_theirs(drift);

        let edits = self.plan.drift.iter().filter(is_edit).count();

        self.plan.drift.retain(|drift| !is_here(drift));

        let what = match edits {
            0 => return,
            1 => "1 thing in it was changed outside Keela, and shows".to_owned(),
            edits => format!("{edits} things in it were changed outside Keela, and show"),
        };

        self.note(path, &format!("{what} once nothing is in the way"));
    }

    /// Finds the parts in the files of this setup that belong to others, and are not as Keela wrote them. A
    /// command takes a whole file, and the plan of this setup says nothing about them.
    fn look_elsewhere(&mut self, wanted: &[Wanted], others: &[Owned]) {
        let paths: BTreeSet<_> =
            wanted.iter().flat_map(|wanted| &wanted.outputs).map(Output::path).collect();

        for path in paths {
            // This plan leaves the parts of others as they are, so the file as it is now says enough.
            let text = read_in(&self.folder, path).ok().flatten().map(|(text, _)| text);
            let text = text.unwrap_or_default();

            for other in others.iter().filter(|other| other.part.path() == path) {
                if !self.is_as_written(&text, other) {
                    let source = other.source.clone();

                    self.plan.elsewhere.insert(Elsewhere { path: path.to_owned(), source });
                }
            }
        }
    }

    /// Remembers the secrets of this setup. Each setup keeps its own, so that one which goes does not stay because
    /// of the others. An old one can only go when no part here has an edit that it could be in.
    fn remember_secrets(&mut self, others: &[Owned]) {
        let is_edited = |other: &Owned| match read_in(&self.folder, other.part.path()) {
            Ok(Some((text, _))) => !self.is_as_written(&text, other),
            Ok(None) => false,
            Err(_) => true,
        };

        let is_needed = self.plan.kept().next().is_some()
            || self.plan.edited_items > 0
            || others.iter().any(is_edited);

        // The other targets of this setup have secrets that this plan does not see.
        let is_whole = |source: &str| source == self.source && !self.is_only;
        let is_gone = |source: &str| !self.plan.owned.iter().any(|one| one.source == source);

        let old = self
            .remembered
            .iter()
            .filter(|secret| is_needed || !is_whole(&secret.source) && !is_gone(&secret.source));

        let mut secrets: BTreeSet<_> = old.cloned().collect();

        for name in self.named.iter().chain(self.secrets.keys()) {
            secrets.insert(Known {
                source: self.source.to_owned(),
                name: name.clone(),
                is_written: self.secrets.contains_key(name),
            });
        }

        self.plan.beside.secrets = secrets;
    }

    fn is_as_written(&self, text: &str, owned: &Owned) -> bool {
        let is_known = |print: String| owned.prints.contains(&print);

        match &owned.part {
            Part::File { .. } => is_known(shared::print_text(text, self.salt)),

            Part::Section { name, .. } => shared::section(text, name)
                .ok()
                .flatten()
                .is_some_and(|text| is_known(shared::print_text(text, self.salt))),

            Part::Entry { format, key, .. } => {
                shared::entry(text, *format, key, self.salt).ok().flatten().is_some_and(is_known)
            }

            Part::Item { format, key, .. } => shared::items(text, *format, key, self.salt)
                .unwrap_or_default()
                .into_iter()
                .any(is_known),
        }
    }

    /// Takes over the commands, without those that show a secret. A plugin only gets its name, but somebody can
    /// have written the value into the setup, too.
    fn leave(&mut self, wanted: &[Wanted]) {
        // It is not written down with such a value either.
        for Wanted { target, outputs, commands, .. } in wanted {
            let is_here = |undo: &Undo| outputs.iter().any(|output| output.path() == undo.of);

            let new = commands.iter().filter_map(|command| command.undo.clone());

            // A file that was there before Keela stays, and so does what belongs to it.
            let new = new.filter(|undo| is_owned_by(&self.plan.owned, &undo.of, target));

            let (new, held): (Vec<_>, Vec<_>) =
                new.partition(|Undo { words, why, .. }| self.is_open(words, &[why]));

            let new = new.into_iter().map(|undo| Undone { target: target.clone(), undo });

            // With a password manager that does not answer, nobody knows more than before, and the old one was fine.
            let is_locked = !held.is_empty() && self.found().is_any_locked;
            let is_held = |undo: &Undo| is_locked && held.iter().any(|held| held.of == undo.of);

            let undone = &mut self.plan.beside.undone;

            undone.retain(|one| one.target != *target || !is_here(&one.undo) || is_held(&one.undo));

            undone.extend(new);
        }

        // Somebody can have changed the record, and nobody should copy more than it looks like.
        self.plan.beside.undone.retain(|one| one.undo.is_sound());

        let commands = wanted.iter().flat_map(|Wanted { target, commands, .. }| {
            commands.iter().map(|command| {
                let Command { words, why, when, .. } = command;
                let is_open = self.is_open(words, &[why, when]);

                Left {
                    target: target.clone(),
                    command: is_open.then(|| Command { undo: None, ..command.clone() }),
                    is_undo: false,
                }
            })
        });

        // With something in the way, nobody knows what goes.
        let undone = self
            .plan
            .beside
            .undone
            .iter()
            .filter(|_| self.plan.conflicts.is_empty())
            .filter(|one| !is_owned_by(&self.plan.owned, &one.undo.of, &one.target));

        let undone = undone.map(|Undone { target, undo: Undo { of, words, why } }| {
            let command = Command {
                words: words.clone(),
                why: why.clone(),
                when: format!("Once the setup has no {of} any more"),
                undo: None,
            };

            Left {
                target: target.clone(),
                command: self.is_open(words, &[why]).then_some(command),
                is_undo: true,
            }
        });

        self.plan.commands = commands.chain(undone).collect();
    }

    /// Whether a command and the lines about it can be shown.
    fn is_open(&self, words: &[String], lines: &[&String]) -> bool {
        !self.is_secret(&words.join(" ")) && !lines.iter().any(|line| self.is_secret(line))
    }

    fn is_secret(&self, text: &str) -> bool {
        let is_in = |value: &str| value.len() >= SHORTEST_SECRET && text.contains(value);

        // A command is what somebody wrote into the setup. Hiding each one for a value that is not set helps nobody.
        self.found().is_any_locked || self.known_values().any(is_in)
    }

    /// Looks which files hide something that the setup writes, once the plan is done.
    fn hidden(&self, wanted: &[Wanted]) -> Vec<Hidden> {
        let mut found = Vec::new();

        for Wanted { target, outputs, hiding, .. } in wanted {
            for Hiding { path, hides, why, .. } in hiding {
                let change = |path: &str| self.plan.files.iter().find(|file| file.path == path);

                let is_there = |path: &str| match change(path) {
                    Some(file) => file.after.is_some(),
                    None => is_there(&self.folder, path),
                };

                let is_mine = |path: &str| outputs.iter().any(|output| output.path() == path);

                // Once it is there, its person has heard of it.
                let is_new = !is_mine(hides)
                    && is_mine(path)
                    && is_there(hides)
                    && change(path).is_some_and(|file| file.before.is_none());

                if !is_there(path) || !(is_new || is_mine(hides)) {
                    continue;
                }

                let owner = self.plan.owned.iter().find(|owned| owned.part.path() == path);

                found.push(Hidden {
                    target: target.clone(),
                    path: hides.clone(),
                    by: path.clone(),
                    is_new,
                    why: if self.is_secret(why) { drift::COVERED.to_owned() } else { why.clone() },
                    setup: owner.map(|owned| owned.source.clone()),
                });
            }
        }

        found
    }

    /// Says which records go with more in them than what was Keela's.
    fn name_records(&mut self, path: &str, records: &[String]) {
        for record in records {
            let why = format!("`{record}` goes as a whole, with what its agent keeps in there");

            self.note(path, &why);
        }
    }

    fn note(&mut self, path: &str, why: &str) {
        self.plan.notes.push(Note { path: path.to_owned(), why: why.to_owned() });
    }
}

impl Plan {
    /// The edits that stay as somebody made them.
    pub fn kept(&self) -> impl Iterator<Item = &Drift> {
        self.drift.iter().filter(|drift| !drift.is_overwritten)
    }

    /// Whether what is there is not what the setup says, also when it is not Keela's to change. Once the plan
    /// `is_done`, only an edit that stays makes a difference.
    pub fn differs(&self, is_done: bool) -> bool {
        let has_change =
            !self.changes.is_empty() || !self.abilities.is_empty() || !self.conflicts.is_empty();

        !is_done && has_change || self.edited_items > 0 || self.kept().next().is_some()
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
    /// It is not as Keela wrote it, and nobody said yet what becomes of it.
    Drifted,
    /// It is like that, and stays.
    Held,
    /// Somebody else put something else there.
    InTheWay,
}

const NOT_KEELAS: &str = "it is there already, and Keela did not write it. Bring what the setup lacks of it into the setup, and then \
     move it away";

/// What to do with one part. `is_right` is about everything that the checksum does not say.
fn step(found: Option<&str>, print: &str, old: Option<&Owned>, is_right: bool) -> Step {
    let Some(found) = found else { return Step::Do(Action::Add) };

    let is_same = found == print && is_right;

    match old {
        Some(_) if is_same => Step::Nothing,
        Some(old) if old.prints.contains(found) => Step::Do(Action::Change),

        Some(_) => Step::Drifted,

        None if is_same => Step::Theirs,
        None => Step::InTheWay,
    }
}

/// The name of an entry in its file. Everything else is the file itself, or stands alone in it.
fn key_of(part: &Part) -> Option<String> {
    match part {
        Part::Entry { key, .. } | Part::Item { key, .. } => Some(key.join(".")),
        Part::File { .. } | Part::Section { .. } => None,
    }
}

/// Whether two parts cannot both be there.
fn is_in_the_way(one: &Part, other: &Part) -> bool {
    match (one, other) {
        (Part::Section { name, .. }, Part::Section { name: other, .. }) => name == other,

        (Part::Item { key, format, .. }, Part::Item { key: other, format: way, .. })
            if key == other =>
        {
            format != way
        }

        (
            Part::Entry { key, format, .. } | Part::Item { key, format, .. },
            Part::Entry { key: other, format: way, .. }
            | Part::Item { key: other, format: way, .. },
        ) => format != way || key.starts_with(other) || other.starts_with(key),

        _ => true,
    }
}

/// Whether two paths are different and cannot both be files: one is the folder of the other, or some
/// systems see no difference.
fn is_one_place(one: &str, other: &str) -> bool {
    let (small, large) = (one.to_ascii_lowercase(), other.to_ascii_lowercase());

    one != other && (small == large || is_in(&small, &large) || is_in(&large, &small))
}

/// The format of a part that shares its file with other entries.
fn format_of(part: &Part) -> Option<Format> {
    match part {
        Part::Entry { format, .. } | Part::Item { format, .. } => Some(*format),
        Part::File { .. } | Part::Section { .. } => None,
    }
}

/// What became of the parts of Keela that a setup does not have any more.
struct Past<'p> {
    /// Somebody changed them, so they stay.
    edited: &'p [Part],
    /// They were as Keela wrote them, and are gone.
    removed: &'p [&'p Part],
}

fn is_record(key: &[String]) -> bool {
    key.last().is_some_and(|name| record_in(name).is_some())
}

/// Whether a part is an entry or an item at a key, or further inside.
fn is_under(part: &Part, key: &[String]) -> bool {
    matches!(part, Part::Entry { key: inner, .. } | Part::Item { key: inner, .. } if inner.starts_with(key))
}

/// Takes away what Keela made around its parts, once nothing needs it and nothing is in there. `known`
/// says what the file is, and which of its keys are lists. The records that go with more in them come back.
fn clean<'k>(
    file: &mut Working<'_>,
    known: &[&Part],
    needed: impl Iterator<Item = &'k Part>,
    past: &Past<'_>,
) -> Result<Vec<String>, String> {
    let format = known.iter().copied().find_map(format_of);

    let needs: Vec<_> = needed
        .filter_map(|part| match part {
            Part::File { .. } => None,
            Part::Section { .. } => Some(Need { format: None, key: &[], is_item: false }),

            Part::Entry { key, format, .. } => {
                Some(Need { format: Some(*format), key, is_item: false })
            }

            Part::Item { key, format, .. } => {
                Some(Need { format: Some(*format), key, is_item: true })
            }
        })
        .collect();

    let is_list = |made: &[String]| {
        known.iter().find_map(|part| match part {
            Part::Item { key, .. } if key == made => Some(true),

            Part::Entry { key, .. } | Part::Item { key, .. } if key.starts_with(made) => {
                Some(false)
            }

            _ => None,
        })
    };

    let is_needed = |made: &[String]| {
        needs.iter().any(|need| {
            need.format == format
                && need.key.starts_with(made)
                && (made.is_empty()
                    || if made.len() == need.key.len() {
                        need.is_item && is_list(made) == Some(true)
                    } else {
                        is_list(made) == Some(false)
                    })
        })
    };

    let is_edited = |made: &[String]| {
        past.edited.iter().any(|part| part.path() == file.path && is_under(part, made))
    };

    // With an edit in it, a record is not only Keela's, also when it is still needed now.
    file.made.retain(|made| !is_record(made) || !is_edited(made));

    let mut records = Vec::new();

    // From the inside out, because a table is empty once the one in it is gone.
    for made in file.made.clone().into_iter().rev().filter(|made| !is_needed(made)) {
        file.made.remove(&made);

        if is_edited(&made) {
            continue;
        }

        let Some(text) = &file.text else { continue };

        // A record goes with what its program wrote into it. When nothing of Keela was left in there, somebody made
        // something else of it.
        if let Some(format) = format.filter(|_| is_record(&made)) {
            let is_alone = match shared::is_alone(text, format, &made) {
                // Somebody made something else of the list, and then no record is in it.
                Err(shared::SharedError::NoList(_) | shared::SharedError::NoTable(_)) => continue,
                is_alone => is_alone.map_err(|error| error.to_string())?,
            };

            if !is_alone && !past.removed.iter().any(|part| is_under(part, &made)) {
                continue;
            }

            if !is_alone {
                records.push(made.join("."));
            }
        }

        let left = match format {
            Some(format) => {
                shared::remove_empty(text, format, &made).map_err(|error| error.to_string())?
            }

            None => text.trim().is_empty().then(String::new),
        };

        match left {
            Some(_) if made.is_empty() => file.text = None,
            Some(left) => file.text = Some(left),

            None => {}
        }
    }

    Ok(records)
}

/// Reads a file that is in the folder itself, and not somewhere a link leads.
pub(crate) fn read_in(folder: &Root, path: &str) -> Result<Option<(String, bool)>, String> {
    let failed = |error: io::Error| format!("it cannot be read: {error}");

    for here in folder.above(path).chain([path]) {
        let found = match folder.symlink_metadata(here) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            found => found.map_err(failed)?,
        };

        if found.is_symlink() {
            let around = folder.way_around(here);

            return Err(format!("{here} is a link, and Keela writes through none{around}"));
        }

        if here != path && !found.is_dir() {
            return Err(format!("{here} is a file, and has to be a folder"));
        }

        if here == path && !found.is_file() {
            return Err("it is no file. Move it away".to_owned());
        }
    }

    let file = folder.open_file(path).map_err(failed)?;
    let is_executable = is_executable(&file.metadata().map_err(failed)?);
    let mut bytes = Vec::new();

    file.take(MOST_BYTES + 1).read_to_end(&mut bytes).map_err(failed)?;

    if bytes.len() as u64 > MOST_BYTES {
        return Err("it has more than 16 MB. Move something out of it".to_owned());
    }

    let text = String::from_utf8(bytes).map_err(|_| "it is no text in UTF-8".to_owned())?;

    Ok(Some((text, is_executable)))
}

/// Finds the names of secrets in what setups can do, as in `${TOKEN}`.
fn used_secrets(able: &[Able]) -> BTreeSet<String> {
    let texts = able.iter().flat_map(|able| able.ability.does.split("${").skip(1));

    let names = texts.filter_map(|text| Some(text.split_once('}')?.0));

    names.filter(|name| is_variable(name)).map(str::to_owned).collect()
}

fn secrets_of(output: &Output) -> BTreeSet<String> {
    match output {
        Output::Entry { value, .. } | Output::Item { value, .. } => value.secrets(),
        _ => BTreeSet::new(),
    }
}

/// The keys that lead to each secret in a value. They end at a list, because an edit can move everything
/// in it to another place.
fn places_of(value: &Value) -> BTreeSet<Vec<String>> {
    let Value::Map(entries) = value else {
        let secrets = value.secrets();

        return secrets.first().map(|_| Vec::new()).into_iter().collect();
    };

    let inside = entries.iter().flat_map(|(key, value)| {
        places_of(value).into_iter().map(|rest| [vec![key.clone()], rest].concat())
    });

    inside.collect()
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
