//! Shows what a program does with the file of a setup, and has it take that once somebody agreed.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use anstyle::Style;

use keela_host::{
    Copied, Installed, Installing, Installs, Taken, TakenNote, Taker, Targets, is_still, printable,
    shells, whole_folder,
};

use keela_target::{Ability, Description, Does, Setting, Stands, Takes};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::plan::Placed;
use crate::report::count;

/// How many names of settings one line has. The plan as JSON has all of them.
const MOST_NAMES: usize = 5;

const DIM: Style = Style::new().dimmed();

/// What Keela does with a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// It is as the setup says, or an edit stays.
    Nothing,
    /// The commands are left to a person, and this is why.
    Leave(String),
    /// Something is wrong, so nothing at all is changed.
    Stop(String),
    /// It has no settings yet.
    Take,
    /// All of its settings are replaced.
    Replace,
    /// It has the file already, and only the note about that is missing.
    Settle,
    /// It has the file already, and still runs with what it had before.
    Restart,
}

/// A setting that somebody changed in the program since Keela gave it the file.
pub struct Edit {
    pub setting: String,
    /// How somebody names it who wants to overwrite it.
    pub name: String,
    pub is_overwritten: bool,
}

/// What a setup and a person want.
#[derive(Clone, Copy)]
pub struct Want<'w> {
    /// The setup, by its whole path.
    pub source: &'w str,
    /// What the program gets. Nothing when the file is not what the setup says.
    pub text: Option<&'w str>,
    /// What is in the file, and not in the setup.
    pub beside: &'w [String],
    pub overwrite: &'w BTreeSet<String>,
}

/// A program that this plan installs first, so nobody can ask it yet.
struct Coming {
    version: String,
    at: PathBuf,
    takes: Takes,
    folder: Option<PathBuf>,
    strange: Vec<PathBuf>,
}

impl Coming {
    /// Everything that decides where its settings are, because it cannot say it yet.
    fn home(&self) -> String {
        let folder = self.folder.iter().map(|folder| folder.display().to_string());

        let variables = self.takes.variables.iter().filter_map(|name| {
            let value = std::env::var_os(name)?;

            Some(format!("{name}={}", Path::new(&value).display()))
        });

        folder.chain(variables).collect::<Vec<_>>().join(", ")
    }
}

/// One program that takes a file.
pub struct Program {
    pub target: String,
    pub title: String,
    /// Its file, below the root.
    pub file: String,
    here: Result<Taker, String>,
    coming: Option<Coming>,
    /// Why the setup itself is wrong, which no other program makes good.
    wrong: Option<String>,
    pub stands: Option<Stands>,
    taken: Option<Taken>,
    /// What it has now, when that could be asked.
    now: Option<(String, Vec<Setting>)>,
    pub act: Act,
    pub edits: Vec<Edit>,
    /// The setup of whoever set it up until now, or nobody that Keela knows.
    pub takes_over: Option<Option<String>>,
    /// The settings that get another value.
    pub different: Vec<String>,
    /// The settings that the file does not name.
    pub others: Vec<String>,
    /// The checksum of the text that it gets.
    gets: Option<String>,
    /// What people hear when it is done.
    pub said: Vec<String>,
    is_finished: bool,
    /// Whether the plan could not say yet what becomes of it.
    pub is_late: bool,
}

/// A program in a saved plan, by everything that somebody saw of it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedProgram {
    pub target: String,
    does: String,
    /// The program itself, by its path and its checksum.
    program: Option<(String, String)>,
    version: Option<String>,
    home: Option<String>,
    running: bool,
    /// A salted checksum of all of its settings.
    settings: Option<String>,
    /// The same of the file that it gets.
    gets: Option<String>,
}

impl Program {
    /// Finds out how the program of a target is here. It looks at it, and changes nothing.
    pub fn find(
        target: &Description,
        folder: Result<Option<String>, String>,
        strange: &[PathBuf],
        want: Want<'_>,
        installing: Option<&Installing>,
    ) -> Option<Self> {
        let takes = target.takes.clone()?;
        let file = takes.file.clone();
        let Description { name, title, .. } = target;

        let installed = plugin_of(name);

        let folder = folder.and_then(|folder| folder.as_deref().map(whole_folder).transpose());

        let (folder, wrong) = match folder {
            Ok(folder) => (folder, None),
            Err(why) => (None, Some(why)),
        };

        // Without it, the file is all that somebody gets. One that somebody else chose stops everything.
        let found = Taker::search(&takes);
        let (coming_takes, coming_folder) = (takes.clone(), folder.clone());

        // A broken one can still be here. What it says does not count, because this plan replaces it.
        let found = match installing {
            Some(_) => Err("it is not installed yet".to_owned()),
            None => found,
        };

        let is_here = found.is_ok();

        let here = installed.and_then(|installed| {
            found.and_then(|found| Taker::new(installed, takes, found, folder, strange))
        });

        let wrong = wrong.or_else(|| here.as_ref().err().filter(|_| is_here).cloned());

        let coming = installing.map(|one| Coming {
            version: one.version.clone(),
            at: one.at.clone(),
            takes: coming_takes,
            folder: coming_folder,
            strange: strange.to_vec(),
        });

        let mut program = Self {
            target: name.clone(),
            title: title.clone(),
            file,
            here,
            coming,
            wrong,
            stands: None,
            taken: None,
            now: None,
            act: Act::Nothing,
            edits: Vec::new(),
            takes_over: None,
            different: Vec::new(),
            others: Vec::new(),
            gets: None,
            said: Vec::new(),
            is_finished: false,
            is_late: false,
        };

        if let Some(why) = program.wrong.clone() {
            program.act = Act::Stop(why);
        } else if let Err(why) = program.look() {
            program.act = Act::Stop(why);
        } else {
            program.decide(want);
        }

        Some(program)
    }

    fn look(&mut self) -> Result<(), String> {
        let Ok(taker) = &self.here else { return Ok(()) };

        let stands = taker.look()?;

        // Only once, because this Keela holds the note from then on.
        if self.taken.is_none() {
            self.taken = Some(Taken::open(&self.target, &self.title, &stands.home)?);
        }

        let has_note = self.taken.as_ref().is_some_and(|taken| taken.note.is_some());

        self.now = match &stands.cannot {
            _ if !stands.is_set_up => None,
            None => Some(taker.show()?),

            // Only to say what somebody changed, so one that does not show it is no reason to stop.
            Some(_) if has_note => taker.show().ok(),
            Some(_) => None,
        };

        self.stands = Some(stands);

        Ok(())
    }

    /// Decides what happens, from what is known already.
    pub fn decide(&mut self, want: Want<'_>) {
        if self.stands.is_none() && self.here.is_ok() {
            return;
        }

        self.edits = Vec::new();
        self.takes_over = None;
        self.different = Vec::new();
        self.others = Vec::new();
        self.gets = want.text.and_then(|text| Some(self.taken.as_ref()?.print(text)));

        self.act = match want.text {
            // The plan has said why.
            None => Act::Nothing,
            Some(text) => self.decided(want, text).unwrap_or_else(Act::Stop),
        };

        // It would take all of the file, and nobody has seen this.
        if self.is_act() && self.act != Act::Restart && !want.beside.is_empty() {
            self.act = Act::Stop(format!(
                "{} has more than this setup says: {}. {} would take that, too. Take it out of the file, or write it into the \
                 setup",
                self.file,
                names(want.beside),
                self.title
            ));
        }
    }

    fn decided(&mut self, want: Want<'_>, text: &str) -> Result<Act, String> {
        let taker = match &self.here {
            Ok(taker) => taker,
            Err(_) if self.coming.is_some() => return Ok(Act::Take),
            Err(why) => return Ok(Act::Leave(why.clone())),
        };

        let (Some(stands), Some(taken)) = (&self.stands, &self.taken) else {
            return Ok(Act::Nothing);
        };

        let note = taken.note.as_ref();
        let had = note.and_then(|note| note.had.as_ref());
        let began = note.and_then(|note| note.began.as_ref());

        // Only what somebody saw arrive makes it one of this setup.
        let is_ours = had.is_some_and(|had| had.source == want.source);
        let has_it = is_ours && began.is_none() && taken.is_same(text);
        let restarts = stands.is_running && had.is_some_and(|had| had.restarts);

        let edits = |now: &[Setting]| -> Vec<Edit> {
            let edit = |setting: String| {
                let name = format!("{}:{setting}", self.target);

                Edit { is_overwritten: want.overwrite.contains(&name), setting, name }
            };

            taken.changed(now).into_iter().map(edit).collect()
        };

        if let Some(why) = &stands.cannot {
            let edits =
                self.now.as_ref().filter(|_| is_ours).map_or_else(Vec::new, |(_, now)| edits(now));

            // Without its settings, nobody knows whether somebody changed them.
            let is_seen = self.now.is_some();

            let is_done = has_it && !restarts && stands.is_set_up && is_seen && edits.is_empty();

            let act = if is_done { Act::Nothing } else { Act::Leave(why.clone()) };

            self.edits = edits;

            return Ok(act);
        }

        let Some((_, now)) = &self.now else {
            taker.check(text).map_err(|why| self.refused(&why))?;

            return Ok(Act::Take);
        };

        let wanted = taker.settings_in(text)?;

        // Something stopped Keela right after the program took it.
        if began.is_some_and(|began| began.source == want.source)
            && taken.is_same(text)
            && missing(&wanted, now).is_empty()
        {
            return Ok(Act::Settle);
        }

        if is_ours {
            self.edits = edits(now);

            // It would only take the whole file.
            let is_kept = self.edits.iter().any(|edit| !edit.is_overwritten);

            if is_kept || (has_it && self.edits.is_empty()) {
                let act = if restarts { Act::Restart } else { Act::Nothing };

                return Ok(act);
            }
        }

        let value = |all: &[Setting], name: &str| {
            all.iter().find(|one| one.name == name).map(|one| one.value.clone())
        };

        let different: Vec<_> = wanted
            .iter()
            .filter(|one| value(now, &one.name).as_ref() != Some(&one.value))
            .map(|one| one.name.clone())
            .collect();

        if !taker.has(Does::Replace) {
            return Ok(Act::Leave(
                "it is set up already, and Keela can only fill an empty one".to_owned(),
            ));
        }

        taker.check(text).map_err(|why| self.refused(&why))?;

        self.takes_over = (!is_ours).then(|| had.map(|had| had.source.clone()));
        self.different = different;

        self.others = now
            .iter()
            .filter(|one| value(&wanted, &one.name).is_none())
            .map(|one| one.name.clone())
            .collect();

        Ok(Act::Replace)
    }

    fn refused(&self, why: &str) -> String {
        format!("{} refuses {}: {why}", self.title, self.file)
    }

    pub fn is_act(&self) -> bool {
        !self.is_finished
            && matches!(self.act, Act::Take | Act::Replace | Act::Settle | Act::Restart)
    }

    /// Whether the program is not as the setup says, as far as Keela could change that.
    pub fn differs(&self) -> bool {
        self.is_act() || (!self.is_left() && self.edits.iter().any(|edit| !edit.is_overwritten))
    }

    /// Whether the commands of its plugin are left to a person.
    pub fn is_left(&self) -> bool {
        matches!(self.act, Act::Leave(_))
    }

    /// Whether it runs and begins again.
    fn restarts(&self) -> bool {
        self.is_act()
            && self.stands.as_ref().is_some_and(|stands| stands.is_running)
            && self.here.as_ref().is_ok_and(|taker| taker.has(Does::Restart) && taker.is_usual())
    }

    /// Whether it runs, and only a person can start it again.
    fn waits(&self) -> bool {
        self.is_act()
            && !self.restarts()
            && self.stands.as_ref().is_some_and(|stands| stands.is_running)
    }

    /// Whether the program makes a copy of its own, too. It can keep only a few, so one of what Keela put there itself
    /// would only push out another.
    fn saves(&self) -> bool {
        let (Some(taken), Some((shown, now))) = (&self.taken, &self.now) else { return false };

        self.act == Act::Replace
            && taken.copy_of(shown).is_none()
            && (taken.is_different(now) || self.takes_over.is_some())
    }

    /// Whether something that the program can do then is new to it, whoever wrote the file.
    pub fn is_new(&self, ability: &Ability) -> bool {
        let is_known = self.act == Act::Replace
            && self.takes_over.is_none()
            && self.taken.as_ref().is_some_and(|taken| taken.is_allowed(ability));

        self.is_act() && self.act != Act::Restart && !is_known
    }

    /// The folder that the setup names for its settings.
    pub fn folder(&self) -> Option<&Path> {
        let coming = self.coming.as_ref().and_then(|coming| coming.folder.as_deref());

        self.here.as_ref().ok().and_then(Taker::folder).or(coming)
    }

    /// Where the program is, once it was found.
    pub fn path(&self) -> Option<&Path> {
        let coming = self.coming.as_ref().map(|coming| &*coming.at);

        self.here.as_ref().ok().map(Taker::program).or(coming)
    }

    pub fn does(&self) -> &'static str {
        match self.act {
            Act::Nothing => "nothing",
            Act::Leave(_) => "leave",
            Act::Stop(_) => "stop",
            Act::Take => "take",
            Act::Replace => "replace",
            Act::Settle => "settle",
            Act::Restart => "restart",
        }
    }

    pub fn saved(&self) -> SavedProgram {
        let stands = self.stands.as_ref();
        let settings = self.taken.as_ref().zip(self.now.as_ref());

        SavedProgram {
            target: self.target.clone(),
            does: self.does().to_owned(),

            program: match (&self.here, &self.coming) {
                (Ok(taker), _) => {
                    Some((taker.program().display().to_string(), taker.sha256().to_owned()))
                }

                // Its checksum is with the programs that the plan installs.
                (Err(_), Some(coming)) => Some((coming.at.display().to_string(), String::new())),
                (Err(_), None) => None,
            },

            version: stands
                .map(|stands| stands.version.clone())
                .or_else(|| self.coming.as_ref().map(|coming| coming.version.clone())),

            home: stands
                .map(|stands| stands.home.clone())
                .or_else(|| self.coming.as_ref().map(Coming::home)),

            running: stands.is_some_and(|stands| stands.is_running),
            settings: settings.map(|(taken, (_, now))| taken.sum(now)),
            gets: self.gets.clone(),
        }
    }

    /// The commands that Keela runs, in their order.
    pub fn runs(&self, place: &Placed) -> Vec<String> {
        if let Some(Coming { at, takes, folder, .. }) = &self.coming {
            let file = place.path_of(&self.file);

            return Taker::lines_of(takes, at, folder.as_deref(), Does::Take, &file);
        }

        let Ok(taker) = &self.here else { return Vec::new() };

        let mut steps = Vec::new();

        if self.saves() {
            steps.push(Does::Save);
        }

        match self.act {
            Act::Take => steps.push(Does::Take),
            Act::Replace => steps.push(Does::Replace),

            _ => {}
        }

        if self.restarts() {
            steps.push(Does::Restart);
        }

        let file = place.path_of(&self.file);

        steps.into_iter().flat_map(|does| taker.lines(does, &file)).collect()
    }

    /// What happens, one line for each thing. `place` is the folder of a project, when it is about one.
    pub fn lines(&self, place: &Placed, is_home: bool) -> Vec<String> {
        let title = &self.title;
        let mut lines = Vec::new();

        match &self.act {
            Act::Take if self.coming.is_some() => {
                lines.push(format!("It takes {}, unless it finds settings from before", self.file))
            }

            Act::Take => lines.push(format!("It has no settings yet, and takes {}", self.file)),

            Act::Replace => {
                lines.push(match &self.takes_over {
                    None => format!("It takes {} in the place of all its settings", self.file),

                    Some(from) => {
                        let who = match from {
                            Some(source) => format!("for {source}"),
                            None => "and not by Keela".to_owned(),
                        };

                        format!(
                            "It is set up already, {who}. This takes over: {} takes the place of all its settings",
                            self.file
                        )
                    }
                });

                if !self.different.is_empty() {
                    lines.push(format!("Another value for {}", names(&self.different)));
                }

                if !self.others.is_empty() {
                    lines.push(format!(
                        "Not in the file, so {title} decides what becomes of {}",
                        names(&self.others)
                    ));
                }
            }

            Act::Settle => lines.push(format!("It has {} already", self.file)),
            Act::Restart => lines.push("It still runs with what it had before".to_owned()),
            Act::Nothing | Act::Leave(_) | Act::Stop(_) => return lines,
        }

        if self.act == Act::Replace {
            lines.push("Keela keeps a copy of its settings first".to_owned());
        }

        if self.restarts() {
            lines.push("It starts again, which ends what it does at that moment".to_owned());
        }

        if self.waits() {
            lines.push(format!("It runs, and Keela does not start it again. Do that yourself, so that {title} reads the file"));
        }

        let is_own = match &self.coming {
            Some(coming) => coming.folder.is_none(),
            None => self.here.as_ref().is_ok_and(|taker| taker.folder().is_none()),
        };

        if !is_home && is_own && matches!(self.act, Act::Take | Act::Replace) {
            lines.push(format!(
                "This is your own {title}, so the change holds outside of {} as well",
                place.root.display()
            ));
        }

        lines
    }

    /// The same for a plan that people read.
    pub fn text(&self, place: &Placed, is_home: bool, is_done: bool) -> String {
        let mut text = String::new();
        let title = printable(&self.title);

        if let Act::Leave(why) = &self.act {
            let _ = writeln!(
                text,
                "{title} does not get {} from Keela: {}.",
                self.file,
                printable(why)
            );
        }

        let lines = self.lines(place, is_home);

        let head = match (&self.stands, &self.coming) {
            (Some(stands), _) => Some(format!(
                "{} does then, with its settings in {}",
                printable(&stands.version),
                printable(&stands.home)
            )),

            (None, Some(coming)) => {
                Some(format!("{} does then, once it is installed", coming.version))
            }

            (None, None) => None,
        };

        if let (Some(head), false) = (head, lines.is_empty() || is_done) {
            let _ = writeln!(text, "What {title} {head}");

            if let Some(program) = self.path() {
                let _ = writeln!(
                    text,
                    "  The program is {}",
                    printable(&program.display().to_string())
                );
            }

            for line in lines {
                let _ = writeln!(text, "  {}", printable(&line));
            }

            for line in self.runs(place) {
                let _ = writeln!(text, "  {DIM}Keela runs: {}{DIM:#}", printable(&line));
            }
        }

        for Edit { setting, name, is_overwritten } in &self.edits {
            let setting = printable(setting);

            if self.is_left() {
                let _ = writeln!(text, "Somebody changed `{setting}` in {title}, and it stays.");
            } else if *is_overwritten {
                let _ = writeln!(
                    text,
                    "Somebody changed `{setting}` in {title}, and it is overwritten."
                );
            } else {
                let _ = writeln!(
                    text,
                    "Somebody changed `{setting}` in {title}, and it stays. Until then, {title} takes nothing from \
                     this setup. To write what the setup has, add `--overwrite {}`.",
                    shells::word(name)
                );
            }
        }

        text
    }

    /// Looks for the first time at a program that was just installed. What it had already, nobody has seen, so it only
    /// takes the file when it has nothing.
    fn arrive(&mut self, coming: Coming, want: Want<'_>) -> Result<(), String> {
        let Coming { at, takes, folder, strange, .. } = coming;

        let program = Taker::arrived(&takes, &at)?;

        self.here = Ok(Taker::new(plugin_of(&self.target)?, takes, program, folder, &strange)?);

        self.look()?;

        let Some(stands) = &self.stands else { return Ok(()) };

        let (home, is_running) = (stands.home.clone(), stands.is_running);

        self.decide(want);

        self.act = match std::mem::replace(&mut self.act, Act::Nothing) {
            Act::Stop(why) => return Err(why),
            Act::Leave(why) => Act::Leave(why),
            Act::Take if !is_running => Act::Take,
            Act::Nothing if self.edits.is_empty() => Act::Nothing,

            Act::Take => Act::Leave(
                "it runs already, which this plan did not show. `keela plan` shows it now"
                    .to_owned(),
            ),

            _ => Act::Leave(format!(
                "it found settings from before in {home}, which this plan did not show. `keela plan` does it now"
            )),
        };

        self.is_late = self.is_left();

        Ok(())
    }

    /// Looks once more right before the change, and keeps a copy of what is there.
    pub fn prepare(&mut self, want: Want<'_>) -> Result<Option<Copied>, String> {
        if !self.is_act() {
            return Ok(None);
        }

        if let Some(coming) = self.coming.take() {
            return self.arrive(coming, want).map(|()| None);
        }

        let before = self.saved();
        let is_same_program = self.here.as_ref().is_ok_and(Taker::is_same_program);

        self.look()?;

        if !is_same_program || self.saved() != before {
            return Err(format!(
                "{} is different since the plan was made, so nothing was changed. Try again",
                self.title
            ));
        }

        if self.act != Act::Replace {
            return Ok(None);
        }

        let is_saved = self.saves();

        let (Ok(taker), Some(taken), Some((shown, _))) = (&self.here, &self.taken, &self.now)
        else {
            return Ok(None);
        };

        let cannot = |why: String| {
            format!("cannot keep a copy of {} first, so nothing was changed: {why}", self.title)
        };

        // The same as before the last try, so nothing is new since then.
        if let Some(copied) = taken.copy_of(shown) {
            return Ok(Some(copied.clone()));
        }

        let own = taken.keep(shown).map_err(&cannot)?;

        let saved = if is_saved && taker.has(Does::Save) {
            let place = taken.place("saved").map_err(&cannot)?;

            taker.save(&place).map_err(cannot)?
        } else {
            None
        };

        Ok(Some(Copied { own, saved }))
    }

    /// Has the program take the file that was just written.
    pub fn finish(
        &mut self,
        copied: Option<Copied>,
        place: &Placed,
        text: &str,
        able: &[Ability],
    ) -> Result<(), String> {
        let (restarts, waits) = (self.restarts(), self.waits());
        let is_taken = matches!(self.act, Act::Take | Act::Replace);
        let is_replaced = self.act == Act::Replace;

        let (Ok(taker), Some(taken)) = (&self.here, &mut self.taken) else {
            return Ok(());
        };

        let title = &self.title;
        let file = place.path_of(&self.file);

        if is_taken {
            is_still(&file, text)?;
            taken.begin(&place.source, text, &taker.settings_in(text)?, copied)?;

            taker.take(&file, is_replaced).map_err(|why| {
                format!(
                    "{title} did not take {}: {why}{}",
                    self.file,
                    back(taker, taken.note.as_ref())
                )
            })?;
        }

        if is_taken || self.act == Act::Settle {
            let (_, now) = taker.show()?;
            let wanted = taker.settings_in(text)?;
            let missing = missing(&wanted, &now);

            if !missing.is_empty() {
                let runs =
                    if restarts || waits { ". It still runs with what it had before" } else { "" };

                return Err(format!(
                    "{title} did not take all of {}: it has no {}, or something else there{runs}{}",
                    self.file,
                    names(&missing),
                    back(taker, taken.note.as_ref())
                ));
            }

            taken.end(&place.source, text, &wanted, &now, able, restarts || waits)?;
            self.said.push(format!("{title} has {} now.", self.file));

            let before = self.now.iter().flat_map(|(_, before)| before).filter(|_| is_replaced);
            let is_gone = |one: &&Setting| now.iter().all(|now| now.name != one.name);
            let gone: Vec<_> = before.filter(is_gone).map(|one| one.name.clone()).collect();

            if !gone.is_empty() {
                self.said.push(format!("{title} no longer has {}.", names(&gone)));
            }
        }

        if restarts {
            taker.restart().map_err(|why| {
                format!("{title} has the setup, and still runs with what it had before: {why}")
            })?;

            self.said.push(format!("{title} started again."));
        }

        if waits {
            self.said.push(format!(
                "{title} still runs with what it had before. Start it again yourself."
            ));
        }

        // One that does not run begins with what it has.
        if taken.note.as_ref().and_then(|note| note.had.as_ref()).is_some_and(|had| had.restarts) {
            taken.restarted()?;
        }

        if is_replaced {
            self.said
                .push(back(taker, taken.note.as_ref()).trim_start_matches(". ").to_owned() + ".");
        }

        self.is_finished = true;

        Ok(())
    }
}

fn plugin_of(target: &str) -> Result<Installed, String> {
    let targets = Targets::open().map_err(|error| error.to_string())?;
    let mut all = targets.usable().0.into_iter();

    all.find(|one| one.description.name == target)
        .ok_or_else(|| "its plugin was just removed".to_owned())
}

/// Whether the program that Keela installed for a target runs now, with its usual folder or with one that a setup named.
///
/// Fails when nobody can say it.
pub fn runs(
    target: &str,
    homes: &BTreeSet<PathBuf>,
    installs: &Installs,
    strange: &[PathBuf],
) -> Result<bool, String> {
    let Some(takes) = plugin_of(target)?.description.takes else { return Ok(false) };

    let program = installs
        .program_of(target, &takes.program)
        .ok_or_else(|| format!("`{}` is gone", takes.program))?;

    let looked = std::iter::once(None).chain(homes.iter().cloned().map(Some)).map(|folder| {
        let installed = plugin_of(target)?;

        let taker = Taker::new(installed, takes.clone(), program.clone(), folder, strange)?;

        Ok(taker.look()?.is_running)
    });

    let looked: Vec<Result<bool, String>> = looked.collect();

    // One that runs counts more than another one that cannot say it.
    if looked.contains(&Ok(true)) {
        Ok(true)
    } else {
        looked.into_iter().collect::<Result<Vec<_>, _>>().map(|_| false)
    }
}

/// How somebody gets back what was there, as the end of a sentence: from before Keela, and from right before this.
fn back(taker: &Taker, note: Option<&TakenNote>) -> String {
    let copy = |what: &str, Copied { own, saved }: &Copied| {
        let lines = taker.lines(Does::Replace, own);
        let lines: Vec<_> = lines.iter().map(|line| format!("`{line}`")).collect();
        let saved = saved.as_ref().map(|at| format!(", and its own copy is in {at}"));

        format!(
            ". To bring back the settings from {what}, run {}{}",
            lines.join(" and "),
            saved.unwrap_or_default()
        )
    };

    let first = note.and_then(|note| note.first.as_ref());
    let last = note.and_then(|note| note.last.as_ref()).filter(|last| Some(*last) != first);

    let all = [("before Keela", first), ("right before this", last)];

    all.into_iter().filter_map(|(what, one)| one.map(|one| copy(what, one))).collect()
}

/// The settings that a program does not have as a file says it. It can have more inside of one.
fn missing(wanted: &[Setting], now: &[Setting]) -> Vec<String> {
    let has = |wanted: &Setting| {
        now.iter().any(|now| now.name == wanted.name && contains(&now.value, &wanted.value))
    };

    wanted.iter().filter(|wanted| !has(wanted)).map(|wanted| wanted.name.clone()).collect()
}

fn contains(now: &Value, wanted: &Value) -> bool {
    match (now, wanted) {
        (Value::Object(now), Value::Object(wanted)) => wanted
            .iter()
            .all(|(name, wanted)| now.get(name).is_some_and(|now| contains(now, wanted))),

        _ => now == wanted,
    }
}

fn names(all: &[String]) -> String {
    let mut shown: Vec<_> = all.iter().take(MOST_NAMES).map(|name| format!("`{name}`")).collect();

    if all.len() > MOST_NAMES {
        shown.push(count(all.len() - MOST_NAMES, "more setting"));
    }

    match shown.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, first)) => format!("{} and {last}", first.join(", ")),
        None => String::new(),
    }
}

/// What programs keep of a setup that is gone. Their settings are more than what Keela gave them.
pub fn stays(source: &str, target: Option<&str>) -> Vec<String> {
    keela_host::notes_of(source)
        .into_iter()
        .filter(|note| target.is_none_or(|target| target == note.target))
        .map(|note| {
            let before = note.first.map(|before| {
                format!(
                    " What it had before Keela is in {}.",
                    printable(&before.own.display().to_string())
                )
            });

            format!(
                "{} keeps the settings that it took.{}",
                printable(&note.title),
                before.unwrap_or_default()
            )
        })
        .collect()
}
