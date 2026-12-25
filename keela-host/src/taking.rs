//! Has a program take the file of a setup. Its plugin names the commands and reads what they say, and everything that
//! runs, waits, and is remembered is here.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::{Ability, Does, Ended, Ran, Setting, Stands, Takes, Took, Word};
use serde::{Deserialize, Serialize};

use crate::commands::ended_by;
use crate::files::cause;
use crate::folders::{self, Temporary};
use crate::ownership::{Ownership, salt_for};
use crate::paths::plain_form;
use crate::permissions::{program_folders, search};
use crate::plugins::PluginError;
use crate::process::{Limits, Running, Unended};
use crate::shared::print_text;
use crate::shells;
use crate::stop::printable;
use crate::targets::{Installed, Targets, checksum, read_up_to, write_whole};
use crate::trust::{self, Stamp};

/// The version of the note about what a program took.
const NOTE: u32 = 1;

/// More than any program has in its settings.
const MOST_BYTES: u64 = 4_000_000;

/// How much a command may write until it is stopped.
const MOST_OUTPUT: usize = 4_000_000;

/// How much is kept of what it says beside that.
const MOST_SAID: usize = 100_000;

const MOST_WAITING: Duration = Duration::from_secs(10);

/// How many copies are kept until somebody has to look at them.
const MOST_COPIES: usize = 1_000;

/// What such a program gets of the environment, beside the few variables that its plugin names. Everything else stays
/// here, because it often holds keys.
const ENVIRONMENT: [&str; 47] = [
    // Where its files, its login, and other programs are.
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "TMPDIR",
    // How people write here.
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    // How it reaches others.
    "ALL_PROXY",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "all_proxy",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    // The same for Windows, where most programs do not start without some of it.
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
];

/// A program on this computer that takes a file from Keela.
#[derive(Debug)]
pub struct Taker {
    installed: Installed,
    takes: Takes,
    program: PathBuf,
    /// The checksum of the program, and how its file was then.
    sha256: String,
    stamp: Stamp,
    /// The variable and the folder that a setup names.
    folder: Option<(String, PathBuf)>,
    /// Where it finds other programs.
    programs: Option<OsString>,
}

impl Taker {
    /// Takes the program of a plugin that [`Taker::search`] found. Nothing runs.
    ///
    /// # Errors
    ///
    /// Fails when somebody else could choose what runs there: whoever wrote one of the folders in `strange`, or other
    /// people of this computer.
    pub fn new(
        installed: Installed,
        takes: Takes,
        program: PathBuf,
        folder: Option<PathBuf>,
        strange: &[PathBuf],
    ) -> Result<Self, String> {
        trust::check(&program, strange)?;

        let (sha256, stamp) = trust::stamp(&program)?;

        let variable = takes.folder.as_ref().map(|folder| folder.variable.clone());

        let folder = variable.zip(folder);

        let programs = folders_of_programs(strange);

        Ok(Self { installed, takes, program, sha256, stamp, folder, programs })
    }

    /// Where the program is.
    ///
    /// # Errors
    ///
    /// Fails when it is not here.
    pub fn search(takes: &Takes) -> Result<PathBuf, String> {
        search(&takes.program).map_err(|_| {
            format!("there is no program `{}` in the folders of `PATH`", takes.program)
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The checksum of the program.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// Whether the name still means the same program, by its place and all of its content.
    pub fn is_same_program(&self) -> bool {
        Self::search(&self.takes).is_ok_and(|now| now == self.program)
            && trust::stamp(&self.program).is_ok_and(|(sha256, _)| sha256 == self.sha256)
    }

    /// The folder that the setup names.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_ref().map(|(_, folder)| &**folder)
    }

    /// Whether this is the one program that its user has without saying where. Only that one can be the one of a
    /// service, and each variable can move a part of it.
    pub fn is_usual(&self) -> bool {
        self.folder.is_none()
            && self.takes.variables.iter().all(|name| std::env::var_os(name).is_none())
    }

    pub fn has(&self, does: Does) -> bool {
        self.takes.step(does).is_some()
    }

    /// The commands of a step, as somebody can copy them into the shell of this system.
    pub fn lines(&self, does: Does, file: &Path) -> Vec<String> {
        let file = plain_form(file).display().to_string();

        let place = self.folder.as_ref().map(|(name, folder)| (&**name, &**folder));
        let commands = self.takes.step(does).map(|step| &step.commands[..]).unwrap_or_default();

        let word = |word: &Word| match word {
            Word::Text(text) => shells::word(text),
            Word::File => shells::word(&file),
            Word::New => "NEW".to_owned(),
        };

        commands
            .iter()
            .map(|words| {
                let words: Vec<_> = words.iter().map(word).collect();

                shells::line(place, &self.program, &words)
            })
            .collect()
    }

    /// How the program is here now.
    ///
    /// # Errors
    ///
    /// Fails like every step: when a command cannot run, ends with a failure, or its plugin cannot read it.
    pub fn look(&self) -> Result<Stands, String> {
        match self.took(Does::Look, None, None)? {
            Took::Stands(stands) => Ok(stands),
            _ => Err(self.other()),
        }
    }

    /// Whether the program would take this text.
    ///
    /// # Errors
    ///
    /// Fails like every step.
    pub fn check(&self, text: &str) -> Result<(), String> {
        let folder = private()?;

        let name = Path::new(&self.takes.file).file_name().unwrap_or_default();
        let file = folder.path().join(name);

        write_whole(&file, text.as_bytes(), false).map_err(|error| cause(&error))?;

        self.took(Does::Check, Some(&file), None).map(drop)
    }

    /// The settings of the program, and the file that it wrote about them.
    ///
    /// # Errors
    ///
    /// Fails like every step.
    pub fn show(&self) -> Result<(String, Vec<Setting>), String> {
        let folder = private()?;
        let new = folder.path().join("shown");
        let ended = self.run(Does::Show, None, Some(&new))?;

        let text = match read_up_to(&new, MOST_BYTES) {
            Ok(text) => text.and_then(|text| String::from_utf8(text).ok()),
            Err(error) if error.kind() == io::ErrorKind::NotFound && has_failed(&ended) => None,
            Err(error) => return Err(format!("cannot read its settings: {}", cause(&error))),
        };

        if text.is_none() && !has_failed(&ended) {
            return Err("its settings are too long, or are no text".to_owned());
        }

        let ran = Ran { does: Does::Show, ended, file: text };
        let settings = self.settings_of(&ran)?;

        Ok((ran.file.unwrap_or_default(), settings))
    }

    /// The settings in the file of a setup. Nothing runs but the plugin.
    ///
    /// # Errors
    ///
    /// Fails when the plugin cannot read them.
    pub fn settings_in(&self, text: &str) -> Result<Vec<Setting>, String> {
        self.settings_of(&Ran { does: Does::Show, ended: Vec::new(), file: Some(text.to_owned()) })
    }

    fn settings_of(&self, ran: &Ran) -> Result<Vec<Setting>, String> {
        match self.asked(ran)? {
            Took::Settings(settings) => Ok(settings),
            _ => Err(self.other()),
        }
    }

    /// Has the program keep a copy of what it has, and says where that is. One that goes where Keela wants gets the
    /// place `new`.
    ///
    /// # Errors
    ///
    /// Fails like every step.
    pub fn save(&self, new: &Path) -> Result<Option<String>, String> {
        let Took::Done { at } = self.took(Does::Save, None, Some(new))? else {
            return Err(self.other());
        };

        Ok(at.or_else(|| new.exists().then(|| new.display().to_string())))
    }

    /// Gives the file to the program, alone or in the place of what it has.
    ///
    /// # Errors
    ///
    /// Fails like every step.
    pub fn take(&self, file: &Path, replaces: bool) -> Result<(), String> {
        let does = if replaces { Does::Replace } else { Does::Take };

        self.took(does, Some(file), None).map(drop)
    }

    /// Lets the program begin again.
    ///
    /// # Errors
    ///
    /// Fails like every step.
    pub fn restart(&self) -> Result<(), String> {
        self.took(Does::Restart, None, None).map(drop)
    }

    fn took(&self, does: Does, file: Option<&Path>, new: Option<&Path>) -> Result<Took, String> {
        let ended = self.run(does, file, new)?;

        self.asked(&Ran { does, ended, file: None })
    }

    /// Has the plugin read what came of a step. Somebody could have changed it since the last one.
    fn asked(&self, ran: &Ran) -> Result<Took, String> {
        let title = &self.installed.description.title;
        let by_plugin = |why: &dyn std::fmt::Display| format!("the plugin for {title}: {why}");

        let plugin = Targets::open()
            .and_then(|targets| targets.plugin(&self.installed))
            .map_err(|error| by_plugin(&error))?;

        plugin.took(ran).map_err(|error| match error {
            // The reason of the program itself.
            PluginError::Failed(why) => why,
            error => by_plugin(&error),
        })
    }

    fn other(&self) -> String {
        format!("the plugin for {} answered something else", self.installed.description.title)
    }

    /// Runs the commands of a step, until one fails.
    fn run(
        &self,
        does: Does,
        file: Option<&Path>,
        new: Option<&Path>,
    ) -> Result<Vec<Ended>, String> {
        let step =
            self.takes.step(does).ok_or_else(|| "its plugin has no command for it".to_owned())?;

        let until = Instant::now() + limit(does);
        let mut ended = Vec::new();

        for words in &step.commands {
            let words = words.iter().map(|word| match word {
                Word::Text(text) => Some(PathBuf::from(text)),
                Word::File => file.map(plain_form),
                Word::New => new.map(plain_form),
            });

            let words: Option<Vec<_>> = words.collect();
            let words = words.ok_or("a command needs a file that is not there")?;
            let one = self.run_one(&words, file, until, limit(does))?;
            let is_last = one.status != 0;

            ended.push(one);

            if is_last {
                break;
            }
        }

        Ok(ended)
    }

    fn run_one(
        &self,
        words: &[PathBuf],
        file: Option<&Path>,
        until: Instant,
        most: Duration,
    ) -> Result<Ended, String> {
        let name = &self.takes.program;

        let cannot = |error: io::Error| {
            format!("cannot run `{}`: {}", self.program.display(), cause(&error))
        };

        // Somebody could have put another one there since the last look at all of it.
        if !self.stamp.is_of(&self.program) {
            return Err(format!("somebody changed {} just now", self.program.display()));
        }

        let mut command = Command::new(&self.program);

        // Another one of them could lead back to the usual place.
        let own = match &self.folder {
            None => &self.takes.variables[..],
            Some(_) => &[],
        };

        let own = own.iter().map(String::as_str);

        let around =
            ENVIRONMENT.into_iter().chain(own).filter_map(|name| Some((name, value_of(name)?)));

        command.args(words).env_clear().envs(around);
        command.envs(self.folder.iter().map(|(name, folder)| (name, folder)));

        // What a file names without a whole path is beside it. Nothing of the folder where somebody happens to be
        // counts for the others.
        match file.and_then(Path::parent).map(Path::to_owned).or_else(folders::home) {
            Some(folder) => command.current_dir(folder),
            None => command.current_dir(std::env::temp_dir()),
        };

        match &self.programs {
            Some(folders) => command.env("PATH", folders),
            None => command.env_remove("PATH"),
        };

        if cfg!(windows) {
            command.env("NoDefaultCurrentDirectoryInExePath", "1");
        }

        // Whoever ends Keela ends it too.
        crate::group::watch();

        let running = Running::start_with(&mut command, Vec::new(), None).map_err(cannot)?;

        let limits = Limits {
            until,
            most_memory: None,
            most_output: MOST_OUTPUT,
            most_said: MOST_SAID,
            keeps_end: true,
        };

        let ended = running.finish(&limits, || true).map_err(|error| match error {
            Unended::Slow => {
                format!("`{name}` took longer than {} seconds, and was stopped", most.as_secs())
            }

            Unended::Long => {
                format!("`{name}` wrote more than {} MB, and was stopped", MOST_OUTPUT / 1_000_000)
            }

            Unended::Large | Unended::Refused => format!("`{name}` was stopped"),
            Unended::Lost(error) => cannot(error),
        })?;

        let status = ended.status.code().ok_or_else(|| {
            format!("`{name}` was ended by signal {}", ended_by(&ended.status).unwrap_or_default())
        })?;

        let output = String::from_utf8(ended.output)
            .map_err(|_| format!("cannot read what `{name}` wrote: it is not text"))?;

        Ok(Ended { status, output, errors: String::from_utf8_lossy(&ended.said).into_owned() })
    }
}

/// A folder as a setup names it. One without a whole path would be another one in each place.
///
/// # Errors
///
/// Fails when it has none, and when it has a character that cannot be seen, because people read it in a command.
pub fn whole_folder(folder: &str) -> Result<PathBuf, String> {
    if printable(folder) != folder {
        return Err(format!(
            "the folder {folder:?} in the setup has a character that cannot be seen. Take it out"
        ));
    }

    let path = match folder.strip_prefix("~/") {
        Some(rest) => folders::home().map(|home| home.join(rest)),
        None => Some(PathBuf::from(folder)),
    };

    path.filter(|path| path.is_absolute()).ok_or_else(|| {
        format!("the folder {folder:?} in the setup has to be a whole path, or begin with `~/`")
    })
}

fn has_failed(ended: &[Ended]) -> bool {
    ended.iter().any(|ended| ended.status != 0)
}

/// How long a step may take. Taking a file can fetch something.
fn limit(does: Does) -> Duration {
    Duration::from_secs(match does {
        Does::Look | Does::Check | Does::Show => 30,
        Does::Restart => 120,
        Does::Save | Does::Take | Does::Replace => 600,
    })
}

fn private() -> Result<Temporary, String> {
    Temporary::new("take").map_err(|error| format!("cannot make a folder: {}", cause(&error)))
}

/// What Keela knows about the settings that a program has from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakenNote {
    version: u32,
    /// The target, and what people call it.
    pub target: String,
    pub title: String,
    /// Where the program keeps its settings.
    home: String,
    /// The last file that it was seen to have. Without one, nothing in the program is Keela's.
    pub had: Option<Had>,
    /// A file that it was about to take after that. Nobody saw how that ended.
    pub began: Option<Began>,
    /// What it had before the first file, for good.
    pub first: Option<Copied>,
    /// What it had right before the last one.
    pub last: Option<Copied>,
}

/// A file that a program has. Everything about its content is a salted checksum.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Had {
    /// The setup of the file, by its whole path.
    pub source: String,
    print: String,
    /// Each setting that the file names, as the program says it.
    settings: BTreeMap<String, String>,
    /// All settings of the program right after that, as one.
    all: String,
    /// What somebody allowed with it.
    able: BTreeSet<String>,
    /// Whether the program still has to begin again.
    pub restarts: bool,
}

/// A file that a program was about to take.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Began {
    pub source: String,
    print: String,
    /// Each setting in it. A part of them can have arrived.
    settings: BTreeMap<String, String>,
}

/// The copies of what a program had: the one of Keela, and what the program says about its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Copied {
    pub own: PathBuf,
    pub saved: Option<String>,
}

/// The note about one program with its settings. No other Keela can work with it until this is dropped.
#[derive(Debug)]
pub struct Taken {
    path: PathBuf,
    target: String,
    title: String,
    home: String,
    salt: String,
    pub note: Option<TakenNote>,
    _lock: File,
}

impl Taken {
    /// Opens the note about a target whose program keeps its settings in `home`.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be read, or another Keela works with it.
    pub fn open(target: &str, title: &str, home: &str) -> Result<Self, String> {
        let state =
            Ownership::usual().ok_or("nothing says where your home folder is. Set `HOME`")?;
        let folder = state.join("taken");
        let name = checksum(format!("{target} {home}").as_bytes());
        let path = folder.join(format!("{name}.json"));

        let failed = |error: io::Error| format!("cannot use {}: {}", path.display(), cause(&error));

        folders::make_private(&state)
            .and_then(|()| folders::make_private(&folder))
            .map_err(failed)?;

        if !folders::is_private(&state) || !folders::is_private(&folder) {
            return Err(format!(
                "{} has to belong to you, and nobody else may open it. Close it with `chmod 700`",
                folder.display()
            ));
        }

        let lock =
            folders::lock(&path.with_extension("lock"), MOST_WAITING).map_err(failed)?.ok_or(
                "another Keela works with the same program right now. Try again once it is done",
            )?;

        let salt = salt_for(&state.join("key"), &name).map_err(failed)?;

        let note = match read_up_to(&path, MOST_BYTES) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed(error)),

            Ok(text) => {
                let note = text.and_then(|text| serde_json::from_slice::<TakenNote>(&text).ok());

                Some(note.filter(|note| note.version == NOTE && note.home == home).ok_or_else(|| {
                    format!(
                        "{} is damaged or of another Keela, so nobody knows what this one set up. Move it away, and \
                         Keela treats everything that is there as yours",
                        path.display()
                    )
                })?)
            }
        };

        Ok(Self {
            path,
            target: target.to_owned(),
            title: title.to_owned(),
            home: home.to_owned(),
            salt,
            note,
            _lock: lock,
        })
    }

    /// Whether the program was seen to have this file, or was about to take it.
    pub fn is_same(&self, text: &str) -> bool {
        let print = print_text(text, &self.salt);
        let note = self.note.as_ref();

        note.and_then(|note| note.had.as_ref()).is_some_and(|had| had.print == print)
            || note.and_then(|note| note.began.as_ref()).is_some_and(|began| began.print == print)
    }

    /// The settings that somebody changed since the program had them from Keela. After a file that nobody saw arrive, a
    /// setting can also be as that one has it, or be gone with it.
    pub fn changed(&self, now: &[Setting]) -> Vec<String> {
        let now = self.prints(now.iter());
        let had = self.note.iter().filter_map(|note| note.had.as_ref());
        let began = self.note.as_ref().and_then(|note| note.began.as_ref());

        had.flat_map(|had| &had.settings)
            .filter(|(name, print)| {
                let is_as = |other: Option<&String>| now.get(*name) == other;

                !is_as(Some(*print)) && !began.is_some_and(|began| is_as(began.settings.get(*name)))
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// Whether the program has something that Keela did not see there last.
    pub fn is_different(&self, now: &[Setting]) -> bool {
        let had = self.note.as_ref().and_then(|note| note.had.as_ref());

        had.is_none_or(|had| had.all != self.sum(now))
    }

    /// Whether somebody allowed this when the program took its last file.
    pub fn is_allowed(&self, ability: &Ability) -> bool {
        let had = self.note.as_ref().and_then(|note| note.had.as_ref());

        had.is_some_and(|had| had.able.contains(&self.print_able(ability)))
    }

    fn print_able(&self, ability: &Ability) -> String {
        let Ability { kind, name, does, .. } = ability;

        print_text(&format!("{} {name:?} {does}", kind.text()), &self.salt)
    }

    /// A salted checksum of a file.
    pub fn print(&self, text: &str) -> String {
        print_text(text, &self.salt)
    }

    fn prints<'s>(&self, settings: impl Iterator<Item = &'s Setting>) -> BTreeMap<String, String> {
        settings
            .map(|one| (one.name.clone(), print_text(&one.value.to_string(), &self.salt)))
            .collect()
    }

    /// One checksum for all settings, to see whether anything is different.
    pub fn sum(&self, settings: &[Setting]) -> String {
        let prints = self.prints(settings.iter());
        let lines: String =
            prints.iter().map(|(name, print)| format!("{name:?} {print}\n")).collect();

        checksum(lines.as_bytes())
    }

    /// The newest copy, when a program has exactly that now.
    pub fn copy_of(&self, text: &str) -> Option<&Copied> {
        let last = self.note.as_ref()?.last.as_ref()?;
        let kept = read_up_to(&last.own, MOST_BYTES).ok().flatten()?;

        (kept == text.as_bytes()).then_some(last)
    }

    /// Keeps what a program had, and says where. A copy never takes the place of another one.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn keep(&self, text: &str) -> Result<PathBuf, String> {
        let path = self.place("before")?;

        write_whole(&path, text.as_bytes(), false)
            .map_err(|error| format!("cannot write {}: {}", path.display(), cause(&error)))?;

        Ok(path)
    }

    /// A place for a copy, where nothing is yet.
    ///
    /// # Errors
    ///
    /// Fails when there are too many.
    pub fn place(&self, what: &str) -> Result<PathBuf, String> {
        (1..MOST_COPIES)
            .map(|number| self.path.with_extension(format!("{what}-{number}")))
            .find(|path| path.symlink_metadata().is_err())
            .ok_or_else(|| format!("too many copies are beside {}", self.path.display()))
    }

    /// Notes that a program is about to take a file, with the copy of what it has. What it was seen to have before stays
    /// known.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn begin(
        &mut self,
        source: &str,
        text: &str,
        wanted: &[Setting],
        copied: Option<Copied>,
    ) -> Result<(), String> {
        let mut note = self.note.clone().unwrap_or_else(|| TakenNote {
            version: NOTE,
            target: self.target.clone(),
            title: self.title.clone(),
            home: self.home.clone(),
            had: None,
            began: None,
            first: None,
            last: None,
        });

        // Once it had something from Keela, nothing is from before that any more.
        if note.first.is_none() && note.had.is_none() {
            note.first.clone_from(&copied);
        }

        note.last = copied.or(note.last);

        note.began = Some(Began {
            source: source.to_owned(),
            print: print_text(text, &self.salt),
            settings: self.prints(wanted.iter()),
        });

        self.write(note)
    }

    /// Notes that the program has the file, once somebody saw that all of it is there.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn end(
        &mut self,
        source: &str,
        text: &str,
        wanted: &[Setting],
        now: &[Setting],
        able: &[Ability],
        restarts: bool,
    ) -> Result<(), String> {
        let is_named = |one: &&Setting| wanted.iter().any(|wanted| wanted.name == one.name);
        let settings = self.prints(now.iter().filter(is_named));
        let able = able.iter().map(|ability| self.print_able(ability)).collect();
        let all = self.sum(now);

        let had = Had {
            source: source.to_owned(),
            print: self.print(text),
            settings,
            all,
            able,
            restarts,
        };

        self.change(|note| {
            note.had = Some(had);
            note.began = None;
        })
    }

    /// Notes that it began again with what it has.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn restarted(&mut self) -> Result<(), String> {
        self.change(|note| {
            if let Some(had) = &mut note.had {
                had.restarts = false;
            }
        })
    }

    fn change(&mut self, how: impl FnOnce(&mut TakenNote)) -> Result<(), String> {
        let mut note = self.note.clone().ok_or("nothing began")?;

        how(&mut note);
        self.write(note)
    }

    fn write(&mut self, note: TakenNote) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(&note).map_err(|error| error.to_string())?;

        write_whole(&self.path, &text, false)
            .map_err(|error| format!("cannot write {}: {}", self.path.display(), cause(&error)))?;

        self.note = Some(note);

        Ok(())
    }
}

/// What programs have from a setup. One that cannot be read is left out, because this is only for people.
pub fn notes_of(source: &str) -> Vec<TakenNote> {
    let folder = Ownership::usual().map(|state| state.join("taken"));

    let files = folder.and_then(|folder| fs::read_dir(folder).ok());

    files
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "json"))
        .filter_map(|path| read_up_to(&path, MOST_BYTES).ok().flatten())
        .filter_map(|text| serde_json::from_slice::<TakenNote>(&text).ok())
        .filter(|note| {
            let had = note.had.as_ref().map(|had| &had.source);

            had.or(note.began.as_ref().map(|began| &began.source)).is_some_and(|of| of == source)
        })
        .collect()
}

/// Reads a file that a program is about to take, when it is still the one that somebody saw.
///
/// # Errors
///
/// Fails when it is another one.
pub fn is_still(path: &Path, text: &str) -> Result<(), String> {
    let shown = path.display();

    let now = fs::read(path).map_err(|error| format!("cannot read {shown}: {}", cause(&error)))?;

    if now == text.as_bytes() { Ok(()) } else { Err(format!("somebody changed {shown} just now")) }
}

/// The folders in which the program finds others: only those where Keela would run one itself. One without a whole path
/// would be in the folder where it runs.
fn folders_of_programs(strange: &[PathBuf]) -> Option<OsString> {
    std::env::var_os("PATH")?;

    safe_ones(&program_folders(), strange)
}

/// The safe ones of these folders, as a `PATH`. There is none when no folder is left, because an empty one means the
/// folder where the program runs.
fn safe_ones(folders: &[PathBuf], strange: &[PathBuf]) -> Option<OsString> {
    let safe: Vec<_> =
        folders.iter().filter(|folder| trust::is_safe_folder(folder, strange)).collect();

    if safe.is_empty() { None } else { std::env::join_paths(safe).ok() }
}

/// A variable as the program gets it. One with a path has the form that every program can use.
fn value_of(name: &str) -> Option<OsString> {
    std::env::var_os(name).map(|value| plain_form(Path::new(&value)).into_os_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_a_setup_is_the_same_wherever_somebody_stands() {
        let home = folders::home().unwrap();
        let whole = home.join("shop");

        assert_eq!(whole_folder("~/shop").unwrap(), whole);
        assert_eq!(whole_folder(whole.to_str().unwrap()).unwrap(), whole);

        for folder in ["shop", "./shop", "", "~", "~ada/shop"] {
            assert_eq!(
                whole_folder(folder).unwrap_err(),
                format!(
                    "the folder {folder:?} in the setup has to be a whole path, or begin with `~/`"
                )
            );
        }
    }

    /// Another program would run in each folder where somebody calls Keela.
    #[test]
    fn a_program_finds_others_only_in_whole_folders() {
        let folders = folders_of_programs(&[]).unwrap();

        assert!(std::env::split_paths(&folders).all(|folder| folder.is_absolute()));
    }

    #[test]
    fn a_program_gets_no_empty_path_when_no_folder_is_safe() {
        let nowhere = folders::home().unwrap().join("there-is-no-such-folder");

        assert_eq!(safe_ones(&[nowhere], &[]), None);
        assert_eq!(safe_ones(&[], &[]), None);
    }
}
