//! Has a program take the file of a setup. Its plugin names the commands and reads what they say, and everything that
//! runs, waits, and is remembered is here.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::{Does, Ended, Ran, Setting, Stands, Takes, Took, Word};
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
use crate::targets::{Installed, Targets, checksum, read_up_to, write_whole};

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
    /// The variable and the folder that a setup names.
    folder: Option<(String, PathBuf)>,
}

impl Taker {
    /// Looks for the program of a plugin. Nothing runs.
    ///
    /// # Errors
    ///
    /// Fails when the program is not here.
    pub fn find(
        installed: Installed,
        takes: Takes,
        folder: Option<PathBuf>,
    ) -> Result<Self, String> {
        let program = search(&takes.program).map_err(|_| {
            format!("there is no program `{}` in the folders of `PATH`", takes.program)
        })?;

        let variable = takes.folder.as_ref().map(|folder| folder.variable.clone());

        let folder = variable.zip(folder);

        Ok(Self { installed, takes, program, folder })
    }

    /// The folder that the setup names.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_ref().map(|(_, folder)| &**folder)
    }

    /// Whether this is the one program that its user has without saying where. Only that one can be the one of a
    /// service.
    pub fn is_usual(&self) -> bool {
        let variable = self.takes.folder.as_ref().map(|folder| &folder.variable);

        self.folder.is_none() && variable.is_none_or(|name| std::env::var_os(name).is_none())
    }

    pub fn has(&self, does: Does) -> bool {
        self.takes.step(does).is_some()
    }

    /// The commands of a step, as they run with a file.
    pub fn lines(&self, does: Does, file: &Path) -> Vec<String> {
        let lines = self.takes.step(does).map(|step| step.lines(&self.takes.program));
        let file = plain_form(file).display().to_string();

        let place = self
            .folder
            .as_ref()
            .map(|(name, folder)| format!("{name}={} ", folder.display()))
            .unwrap_or_default();

        lines
            .into_iter()
            .flatten()
            .map(|line| format!("{place}{}", line.replace(" FILE", &format!(" {file}"))))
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

        match folders_of_programs() {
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
/// Fails when it has none.
pub fn whole_folder(folder: &str) -> Result<PathBuf, String> {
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
    /// The setup of the file, by its whole path.
    pub source: String,
    /// The salted checksum of the file.
    print: String,
    /// Whether the program has it. Otherwise something stopped Keela in the middle.
    pub is_taken: bool,
    /// Whether the program still has to begin again.
    pub restarts: bool,
    /// The salted checksum of each setting that the file names, as the program says it.
    settings: BTreeMap<String, String>,
    /// The settings from before Keela, as the program wrote them.
    pub before: Option<PathBuf>,
    /// Where the program has its own copy.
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

    /// Whether the file is the one that the program took last.
    pub fn is_same(&self, text: &str) -> bool {
        self.note.as_ref().is_some_and(|note| note.print == print_text(text, &self.salt))
    }

    /// The settings that somebody changed since Keela gave them to the program.
    pub fn changed(&self, now: &[Setting]) -> Vec<String> {
        let now = self.prints(now.iter());
        let known = self.note.iter().flat_map(|note| &note.settings);

        known
            .filter(|(name, print)| now.get(*name) != Some(*print))
            .map(|(name, _)| name.clone())
            .collect()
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

    /// Notes that a program is about to take a file.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn begin(
        &mut self,
        source: &str,
        text: &str,
        before: Option<PathBuf>,
        saved: Option<String>,
        is_running: bool,
    ) -> Result<(), String> {
        let old = self.note.take();

        let (old_before, old_saved) = old.map_or((None, None), |note| (note.before, note.saved));

        self.write(TakenNote {
            version: NOTE,
            target: self.target.clone(),
            title: self.title.clone(),
            home: self.home.clone(),
            source: source.to_owned(),
            print: print_text(text, &self.salt),
            is_taken: false,
            restarts: is_running,
            settings: BTreeMap::new(),
            before: before.or(old_before),
            saved: saved.or(old_saved),
        })
    }

    /// Notes that it has the file, and what it says about each setting in it.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn end(&mut self, wanted: &[Setting], now: &[Setting]) -> Result<(), String> {
        let is_named = |one: &&Setting| wanted.iter().any(|wanted| wanted.name == one.name);
        let settings = self.prints(now.iter().filter(is_named));

        self.change(|note| {
            note.settings = settings;
            note.is_taken = true;
        })
    }

    /// Notes that it began again with what it has.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written.
    pub fn restarted(&mut self) -> Result<(), String> {
        self.change(|note| note.restarts = false)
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
        .filter(|note| note.source == source)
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

/// The folders in which the program finds others. One without a whole path would be in the folder where it runs.
fn folders_of_programs() -> Option<OsString> {
    std::env::var_os("PATH")?;
    std::env::join_paths(program_folders()).ok()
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
        let folders = folders_of_programs().unwrap();

        assert!(std::env::split_paths(&folders).all(|folder| folder.is_absolute()));
    }
}
