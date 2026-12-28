//! Takes the value of a secret from a password manager, through the command line tool of its maker.
//!
//! Where a value is kept is said by a person, on their own computer. A setup only has names, because it can
//! come from a stranger, who would otherwise choose what is read out of the vault.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::is_secret_name;
use serde::{Deserialize, Serialize};

use crate::folders;
use crate::permissions::search;
use crate::process::{Ended, Limits, Running, Unended};
use crate::stop::printable;
use crate::targets::{read_up_to, write_whole};

/// Somebody can have to unlock the vault first.
const PATIENCE: Duration = Duration::from_secs(120);

/// More than any key or certificate has.
const MOST_VALUE_BYTES: usize = 1_000_000;

const MOST_SAID_BYTES: usize = 4_000;

/// How many characters of what a tool says an error shows.
const MOST_SHOWN: usize = 300;

/// The file with the places. No value is ever in it.
const FILE: &str = "secrets.json";

const LOCK: &str = "secrets.lock";

const VERSION: u32 = 1;

const MOST_BYTES: u64 = 4_000_000;

const MOST_ADDRESS_BYTES: usize = 1_000;

/// How long another Keela can take to write something down.
const MOST_WAITING: Duration = Duration::from_secs(10);

/// The places of secrets as people write them.
const HOW: &str = "Write it as in `op://Work/Tickets/token` for 1Password, `bitwarden://` with the ID of an item for \
                   Bitwarden, or `pass://work/tickets` for pass";

/// Something that keeps secrets, and has a tool for the command line.
struct Manager {
    title: &'static str,
    scheme: &'static str,
    program: &'static str,
    /// What stands before the place in a command.
    arguments: &'static [&'static str],
    /// Whether the tool wants the whole address, and not only what stands behind the scheme.
    takes_address: bool,
    /// How much of what it prints is the value.
    prints: Prints,
    is_place: fn(&str) -> bool,
    /// Whether a place is a folder, whose list the tool prints as if that were a secret. It gets the folder where the
    /// tool runs, too.
    is_folder: fn(&str, &Path) -> bool,
}

/// Why there is no value.
#[derive(Debug, Clone)]
struct Failure {
    why: String,
    /// Whether nobody answered in time. Another question would only wait as long again.
    is_slow: bool,
}

impl From<String> for Failure {
    fn from(why: String) -> Self {
        Self { why, is_slow: false }
    }
}

#[derive(Clone, Copy)]
enum Prints {
    Value,
    /// People keep notes in the lines below.
    FirstLine,
}

const MANAGERS: [Manager; 3] = [
    // https://www.1password.dev/cli/reference/commands/read
    Manager {
        title: "1Password",
        scheme: "op://",
        program: "op",
        arguments: &["read", "--no-newline"],
        takes_address: true,
        prints: Prints::Value,
        is_place: |place| {
            let (path, _) = place.split_once('?').unwrap_or((place, ""));
            let parts = path.split('/');

            matches!(parts.clone().count(), 3 | 4) && parts.into_iter().all(|part| !part.is_empty())
        },
        is_folder: |_, _| false,
    },
    // https://bitwarden.com/help/cli/. It also takes words to search for, which can find another item one day.
    Manager {
        title: "Bitwarden",
        scheme: "bitwarden://",
        program: "bw",
        arguments: &["--nointeraction", "--raw", "get", "password"],
        takes_address: false,
        prints: Prints::Value,
        is_place: is_id,
        is_folder: |_, _| false,
    },
    // https://git.zx2c4.com/password-store/about/
    Manager {
        title: "pass",
        scheme: "pass://",
        program: "pass",
        arguments: &["show"],
        takes_address: false,
        prints: Prints::FirstLine,
        is_place: |place| {
            place.split('/').all(|part| !matches!(part, "" | "." | "..") && !part.starts_with('-'))
        },
        is_folder,
    },
];

/// The place of a secret in a password manager.
struct Kept<'a> {
    manager: &'static Manager,
    address: &'a str,
    place: &'a str,
}

/// The places that this user named.
#[derive(Debug, Clone)]
pub struct Vaults {
    folder: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    version: u32,
    secrets: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

/// The values of secrets, each of which is only asked for once.
pub struct Values {
    /// Or why nobody knows them.
    places: Result<BTreeMap<String, String>, String>,
    found: RefCell<BTreeMap<String, Result<String, String>>>,
    /// What to say of the managers that gave no answer in time, by their titles.
    slow: RefCell<BTreeMap<&'static str, String>>,
}

impl<'a> Kept<'a> {
    fn read(address: &'a str) -> Result<Self, String> {
        let found = MANAGERS
            .iter()
            .find_map(|manager| address.strip_prefix(manager.scheme).map(|place| (manager, place)));

        let Some((manager, place)) = found else {
            return Err(format!("this is no place in a password manager that Keela knows. {HOW}"));
        };

        let is_right = !place.is_empty()
            && address.len() <= MOST_ADDRESS_BYTES
            && printable(address) == address
            && (manager.is_place)(place);

        if !is_right {
            return Err(format!("{} has no such place. {HOW}", manager.title));
        }

        Ok(Self { manager, address, place })
    }

    /// Asks its tool, with the whole environment of the person, which it can need to unlock the vault. It has no terminal.
    fn value(&self) -> Result<String, Failure> {
        let Manager { title, program, arguments, prints, .. } = *self.manager;

        // The folder of a project can have settings for the tool, which a stranger wrote.
        let folder = folders::home()
            .filter(|home| home.is_dir())
            .or_else(|| Some(std::env::current_dir().ok()?.ancestors().last()?.to_owned()))
            .ok_or_else(|| "this computer has no folder where a tool can start".to_owned())?;

        if (self.manager.is_folder)(self.place, &folder) {
            return Err(format!("{title} has a folder there, and no secret").into());
        }

        // Windows starts a command with another ending than `.exe` only when somebody names the file.
        let path = search(program)
            .map_err(|_| format!("{title} has the value, and its tool `{program}` is not here"))?;

        let mut command = Command::new(path);
        let wanted = if self.manager.takes_address { self.address } else { self.place };

        command.args(arguments).arg(wanted).current_dir(folder);

        // Whoever ends Keela ends it too.
        crate::group::watch();

        let running = Running::start_with(&mut command, Vec::new(), None)
            .map_err(|error| format!("`{program}` of {title} does not start: {error}"))?;

        let limits = Limits {
            until: Instant::now() + PATIENCE,
            most_memory: None,
            most_output: MOST_VALUE_BYTES,
            most_said: MOST_SAID_BYTES,
            keeps_end: true,
        };

        let Ended { status, output, said } =
            running.finish(&limits, || true).map_err(|error| match error {
                Unended::Slow => Failure {
                    why: format!(
                        "{title} gave no answer in {} seconds. It can wait for you to unlock it",
                        PATIENCE.as_secs()
                    ),
                    is_slow: true,
                },

                Unended::Long => format!("{title} gave more than a secret has").into(),

                Unended::Refused | Unended::Large | Unended::Lost(_) => {
                    format!("nobody knows how `{program}` of {title} ended").into()
                }
            })?;

        let output =
            String::from_utf8(output).map_err(|_| format!("what {title} has is no text"))?;

        if !status.success() {
            return Err(format!("{title} says: {}", why(&said, &output)).into());
        }

        let value = match prints {
            Prints::Value => output.strip_suffix('\n').unwrap_or(&output),
            Prints::FirstLine => output.lines().next().unwrap_or_default(),
        };

        if value.is_empty() {
            return Err(format!("what {title} has there is empty").into());
        }

        Ok(value.to_owned())
    }
}

/// Whether `pass` has only a folder under a name. It takes an empty variable for none.
fn is_folder(place: &str, runs_in: &Path) -> bool {
    let store = std::env::var_os("PASSWORD_STORE_DIR").filter(|store| !store.is_empty());
    let store = runs_in.join(store.unwrap_or_else(|| ".password-store".into()));

    store.join(place).is_dir() && !store.join(format!("{place}.gpg")).is_file()
}

/// The end of what a tool said about a failure, without anything that it printed as a value. One line is not enough,
/// because `gpg` says why before it says that it failed.
fn why(said: &[u8], output: &str) -> String {
    let said = String::from_utf8_lossy(said);

    // Node warns about itself, and says how to find out more.
    let is_said = |line: &&str| {
        !line.is_empty() && !line.starts_with("(node:") && !line.starts_with("(Use `node")
    };

    let lines: Vec<_> = said.lines().map(str::trim).filter(is_said).collect();
    let line = lines[lines.len().saturating_sub(2)..].join(" ");
    let line = if line.is_empty() { "nothing" } else { &line };

    let is_told =
        output.lines().any(|value| !value.trim().is_empty() && line.contains(value.trim()));

    if is_told {
        return "nothing that can be shown".to_owned();
    }

    let line: String = line.trim_end_matches('.').chars().take(MOST_SHOWN).collect();

    printable(&line)
}

/// Whether this is an ID as Bitwarden gives them, such as `7ac9cae8-5067-4faf-b6ab-acfd00e2c328`.
fn is_id(text: &str) -> bool {
    let is_part = |(part, length): (&str, usize)| {
        part.len() == length && part.bytes().all(|byte| byte.is_ascii_hexdigit())
    };

    let parts: Vec<_> = text.split('-').collect();

    parts.len() == 5 && parts.into_iter().zip([8, 4, 4, 4, 12]).all(is_part)
}

impl Vaults {
    /// Those of this user.
    ///
    /// # Errors
    ///
    /// Fails when nobody knows where they would be.
    pub fn open() -> Result<Self, String> {
        folders::data().map(Self::in_folder).ok_or_else(|| {
            "this computer has no folder for the data of programs. Set `HOME`".to_owned()
        })
    }

    pub fn in_folder(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The place of each secret that has one.
    ///
    /// # Errors
    ///
    /// Fails when somebody else could have written them, or they cannot be read.
    pub fn places(&self) -> Result<BTreeMap<String, String>, String> {
        let path = self.folder.join(FILE);
        let shown = path.display();

        let text = match read_up_to(&path, MOST_BYTES) {
            Ok(text) => text.unwrap_or_default(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(error) => return Err(format!("cannot read {shown}: {error}")),
        };

        if !folders::is_private(&self.folder) {
            return Err(format!(
                "{} is not closed to other people, so what is in there cannot be trusted",
                self.folder.display()
            ));
        }

        let damaged = |_| format!("{shown} is damaged. Remove it, and add your secrets again");

        // First, because everything else can be different in another version.
        let Version { version } = serde_json::from_slice(&text).map_err(damaged)?;

        if version > VERSION {
            return Err(format!("{shown} comes from a later Keela. Update Keela"));
        }

        let written: Written = serde_json::from_slice(&text).map_err(damaged)?;

        Ok(written.secrets)
    }

    /// Notes where a secret is, once its value could be read there. Gives the place that it had before.
    ///
    /// # Errors
    ///
    /// Fails when there is no value, or it cannot be written down.
    pub fn add(&self, name: &str, address: &str) -> Result<Option<String>, String> {
        if !is_secret_name(name) {
            return Err(
                "this is no name of a secret. Use capital letters, digits, and `_`, as in `API_TOKEN`"
                    .to_owned(),
            );
        }

        Kept::read(address)?.value().map_err(|failure| failure.why)?;

        self.change(|secrets| secrets.insert(name.to_owned(), address.to_owned()))
    }

    /// Forgets the place of a secret, and gives it. The password manager hears nothing of it.
    ///
    /// # Errors
    ///
    /// Fails when it cannot be written down.
    pub fn remove(&self, name: &str) -> Result<Option<String>, String> {
        self.change(|secrets| secrets.remove(name))
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>) -> T,
    ) -> Result<T, String> {
        let failed =
            |error: io::Error| format!("cannot write into {}: {error}", self.folder.display());

        folders::make_private(&self.folder).map_err(failed)?;

        let _lock = folders::lock(&self.folder.join(LOCK), MOST_WAITING)
            .map_err(failed)?
            .ok_or("another Keela writes there right now. Try again once it is done")?;

        let mut secrets = self.places()?;
        let changed = change(&mut secrets);
        let written = Written { version: VERSION, secrets };

        serde_json::to_vec_pretty(&written)
            .map_err(io::Error::from)
            .and_then(|text| write_whole(&self.folder.join(FILE), &text, false))
            .map_err(failed)?;

        Ok(changed)
    }
}

impl Values {
    /// Those that this user has right now.
    pub fn of(vaults: Result<Vaults, String>) -> Self {
        let places = vaults.and_then(|vaults| vaults.places());

        Self { places, found: RefCell::default(), slow: RefCell::default() }
    }

    /// The value of a secret: from the environment, as somebody sets it for one command, or else from the
    /// password manager.
    pub fn get(&self, name: &str) -> Option<String> {
        let from_environment = std::env::var(name).ok();

        if from_environment.as_ref().is_some_and(|value| !value.is_empty()) {
            return from_environment;
        }

        let address = match &self.places {
            Ok(places) => Ok(places.get(name).map(String::as_str)),
            Err(why) => Err(why.clone()),
        };

        let Some(address) = address.transpose() else { return from_environment };

        // Each question can be one for a fingerprint.
        let mut found = self.found.borrow_mut();

        let value = found
            .entry(name.to_owned())
            .or_insert_with(|| address.and_then(|address| self.ask(&Kept::read(address)?)));

        value.as_ref().ok().cloned()
    }

    fn ask(&self, kept: &Kept<'_>) -> Result<String, String> {
        let title = kept.manager.title;

        if let Some(why) = self.slow.borrow().get(title) {
            return Err(why.clone());
        }

        kept.value().map_err(|Failure { why, is_slow }| {
            if is_slow {
                self.slow.borrow_mut().insert(title, why.clone());
            }

            why
        })
    }

    /// Why each secret has no value that somebody needed, although one could be in a password manager.
    pub fn failures(&self) -> BTreeMap<String, String> {
        let found = self.found.borrow();
        let failed = found.iter().filter_map(|(name, value)| Some((name, value.as_ref().err()?)));

        failed.map(|(name, why)| (name.clone(), why.clone())).collect()
    }

    pub fn is_unread(&self, name: &str) -> bool {
        self.found.borrow().get(name).is_some_and(Result::is_err)
    }
}
