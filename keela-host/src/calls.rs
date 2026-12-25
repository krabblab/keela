//! Runs a program of this computer for Keela itself, and never for a setup.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::Ended;

use crate::commands::ended_by;
use crate::files::cause;
use crate::folders;
use crate::paths::plain_form;
use crate::permissions::program_folders;
use crate::process::{Limits, Running, Unended};
use crate::trust;

/// How much a command may write until it is stopped.
const MOST_OUTPUT: usize = 4_000_000;

/// How much is kept of what it says beside that.
const MOST_SAID: usize = 100_000;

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

/// One command with everything that it gets.
pub(crate) struct Call<'a> {
    pub program: &'a Path,
    /// What people call it.
    pub name: &'a str,
    pub words: &'a [PathBuf],
    /// The variables that it gets beside the usual ones.
    pub variables: &'a [String],
    /// A variable with a folder, which wins over the one that is there.
    pub place: Option<(&'a str, &'a Path)>,
    /// Where it finds other programs.
    pub programs: Option<&'a OsStr>,
    /// Where it runs. Without one, that is the home of the user.
    pub folder: Option<&'a Path>,
    pub until: Instant,
    pub most: Duration,
}

impl Call<'_> {
    /// Waits until it ends. Whoever ends Keela ends it, too.
    ///
    /// # Errors
    ///
    /// Fails when it cannot run, is stopped, or writes no text. An end with another number than 0 is no failure here.
    pub fn run(&self) -> Result<Ended, String> {
        let Self { program, name, words, .. } = self;

        let cannot =
            |error: io::Error| format!("cannot run `{}`: {}", program.display(), cause(&error));

        let mut command = Command::new(program);
        let own = self.variables.iter().map(String::as_str);

        let around =
            ENVIRONMENT.into_iter().chain(own).filter_map(|name| Some((name, value_of(name)?)));

        command.args(*words).env_clear().envs(around);
        command.envs(self.place);

        match self.folder.map(Path::to_owned).or_else(folders::home) {
            Some(folder) => command.current_dir(folder),
            None => command.current_dir(std::env::temp_dir()),
        };

        match self.programs {
            Some(folders) => command.env("PATH", folders),
            None => command.env_remove("PATH"),
        };

        if cfg!(windows) {
            command.env("NoDefaultCurrentDirectoryInExePath", "1");
        }

        crate::group::watch();

        let running = Running::start_with(&mut command, Vec::new(), None).map_err(cannot)?;

        let limits = Limits {
            until: self.until,
            most_memory: None,
            most_output: MOST_OUTPUT,
            most_said: MOST_SAID,
            keeps_end: true,
        };

        let ended = running.finish(&limits, || true).map_err(|error| match error {
            Unended::Slow => {
                let seconds = self.most.as_secs();

                format!("`{name}` took longer than {seconds} seconds, and was stopped")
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

/// The folders in which the program finds others: only those where Keela would run one itself. One without a whole path
/// would be in the folder where it runs.
pub(crate) fn folders_of_programs(strange: &[PathBuf]) -> Option<OsString> {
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
