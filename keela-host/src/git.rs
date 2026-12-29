//! Gets the files of a repository with the `git` of this computer.
//!
//! The repository belongs to a stranger. So nothing of it is ever checked out, which leaves no place for
//! hooks, filters, links, and names that mean another file. Git only stores what comes, in an empty
//! folder that goes away again, and gives the contents of single files. It runs with fixed settings, asks
//! nobody anything, and stops when it takes too long or too much.

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::Left;

use crate::imports::Place;
use crate::login::Login;
use crate::process::{Ended, Limits, Running, Unended};
use crate::stop::printable;

/// How long one command can take. A slow connection still gets everything in this time.
pub(crate) const PATIENCE: Duration = Duration::from_secs(120);

/// How much a repository can take on the disk at one commit, as it comes from the network.
const MOST_BYTES: u64 = 100_000_000;

/// How much Git can take at once in memory. What comes is packed, and a small pack can hold something
/// huge.
const MOST_AT_ONCE: &str = "200m";

/// How much memory one process of Git can have, because a server decides how long its answers are.
pub(crate) const MOST_MEMORY: u64 = 1_000_000_000;

/// The names of about 200,000 files.
const MOST_LIST_BYTES: usize = 20_000_000;

const MOST_SAID_BYTES: usize = 4_000;

/// How many characters of what Git says an error shows.
const MOST_SHOWN: usize = 300;

/// How many files are named that are left out.
const MOST_LEFT: usize = 100;

const MOST_NAME_BYTES: usize = 200;

/// Settings that nothing in a repository can change, and nobody elsewhere on this computer.
const SETTINGS: [&str; 15] = [
    "core.askPass=",
    // A larger one passes through piece by piece, however much a small pack makes of it.
    "core.bigFileThreshold=10m",
    "core.fsmonitor=false",
    "core.hooksPath=/dev/null",
    "credential.helper=",
    "fetch.recurseSubmodules=false",
    // One file on the disk, and not one for each object.
    "fetch.unpackLimit=1",
    "gc.auto=0",
    // An address that leads elsewhere is not the one in the source.
    "http.followRedirects=false",
    "http.sslVerify=true",
    "maintenance.auto=false",
    // Each thread takes room for itself, and a computer with many processors would have none left.
    "pack.threads=1",
    "protocol.version=2",
    "submodule.recurse=false",
    // Another address, which the server would choose.
    "transfer.bundleURI=false",
];

/// What Git needs to start and to reach another computer. Everything else stays here, because it can
/// change what Git does.
const ENVIRONMENT: [&str; 20] = [
    "PATH",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "PATHEXT",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    // Where the keys for SSH are on Windows. Elsewhere it asks the system.
    "USERPROFILE",
    "SSH_AUTH_SOCK",
    "http_proxy",
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "no_proxy",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "GIT_SSL_CAINFO",
];

/// It cannot ask, trusts no computer that this user does not know, and runs nothing here.
const SSH: &str = "ssh -oBatchMode=yes -oStrictHostKeyChecking=yes -oPermitLocalCommand=no \
                   -oClearAllForwardings=yes -oForwardAgent=no";

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("only Git can do that, and there is none here. Install it from https://git-scm.com")]
    Missing,
    #[error("Git cannot be used: {0}")]
    Start(io::Error),
    #[error("it took more than {} seconds. Try again with a better connection", PATIENCE.as_secs())]
    Slow,
    #[error("it has more than {} MB at this commit. Keep the setup in a repository of its own", MOST_BYTES / 1_000_000)]
    Large,
    #[error(
        "it has more than {0} files that a `use` can name. Keep the setup in a repository of its own"
    )]
    Many(usize),
    #[error("its Keela files have more than {0} bytes. Keep the setup in a repository of its own")]
    Long(usize),
    #[error("it has too many files to look at. Keep the setup in a repository of its own")]
    Endless,
    #[error(
        "it has two files with the name `{0}`, so nobody can say which one counts. Tell its owner"
    )]
    Twice(String),
    #[error("`{0}` is no name of a branch or a tag. Write it as in `main` or `v1.2`")]
    Name(String),
    #[error("it has no branch and no tag `{0}`. A commit is named by all 40 digits of its ID")]
    Unknown(String),
    #[error("it has a branch and a tag `{0}`. Write `refs/heads/{0}` or `refs/tags/{0}`")]
    Both(String),
    #[error("its answers need more than {} MB of memory. Keep the setup in a repository of its own", MOST_MEMORY / 1_000_000)]
    Memory,
    #[error("it has no commit yet")]
    Empty,
    #[error(
        "it has no folder `{0}` at this commit. A link and another repository inside of it are none"
    )]
    Folder(String),
    /// The server wants to know who asks.
    #[error(
        "it asks for a login, which Keela only has for `https://`. For `ssh://`, it takes a key"
    )]
    Login,
    #[error(
        "it is not public, or there is no repository at this address, and Git has no login saved for it. Set up \
         a credential helper for Git, and log in once with `git ls-remote {0}`. Or use its address with `ssh://`"
    )]
    NoLogin(String),
    #[error(
        "it does not take the login that Git has saved. Log in again with `git ls-remote {0}`, and look whether \
         you may read it. Git has to be 2.31 or later for this"
    )]
    WrongLogin(String),
    #[error(
        "the program that keeps the logins of Git gave no answer in {} seconds. It can wait for you to open your \
         keychain. Do that, and try again", PATIENCE.as_secs()
    )]
    Helper,
    #[error("Git says: {said}. {help}")]
    Failed { said: String, help: &'static str },
    #[error(
        "Git gave an answer that Keela cannot read. Look whether there is a later version of it"
    )]
    Unreadable,
}

/// What a name such as `v1.2` stands for right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub revision: String,
    /// The whole name, such as `refs/tags/v1.2`.
    pub reference: String,
}

/// Which files of a repository count, and how much they can be.
#[derive(Debug, Clone, Copy)]
pub struct Take {
    pub is_usable: fn(&str) -> bool,
    /// How a file ends that somebody will miss when it does not count.
    pub ending: &'static str,
    pub most_files: usize,
    pub most_bytes: usize,
    pub most_file_bytes: usize,
}

/// The files of a repository that count, and why others do not.
#[derive(Debug)]
pub(crate) struct Taken {
    pub texts: BTreeMap<String, String>,
    pub left: Vec<Left>,
}

/// Runs Git in an empty folder.
pub(crate) struct Git<'a> {
    pub program: &'a Path,
    pub folder: &'a Path,
}

/// A file as Git lists it.
struct Entry<'a> {
    mode: &'a str,
    id: &'a str,
    bytes: usize,
    path: String,
}

impl Git<'_> {
    /// Finds the commit that a branch or a tag stands for, or the one that a repository begins with.
    pub fn find(&self, address: &str, name: Option<&str>) -> Result<Commit, GitError> {
        let Some(name) = name.filter(|name| *name != "HEAD") else {
            return self.first(address);
        };

        // Git takes these for a pattern, or for something other than a name.
        let is_name = !name.is_empty()
            && name.len() <= MOST_NAME_BYTES
            && !name
                .contains(|c: char| c.is_control() || c.is_whitespace() || "*?[\\~^:".contains(c));

        if !is_name {
            return Err(GitError::Name(shown(name)));
        }

        let names = if name.starts_with("refs/") {
            vec![name.to_owned()]
        } else {
            vec![format!("refs/heads/{name}"), format!("refs/tags/{name}")]
        };

        // A tag can be an object of its own, and then this is the commit that it is about.
        let peeled = |name: &str| format!("{name}^{{}}");
        let mut arguments = vec!["ls-remote", "--quiet"];

        // Without these, a server sends all that it has, and Git looks for the name afterwards.
        for (start, only) in [("refs/heads/", "--heads"), ("refs/tags/", "--tags")] {
            if names.iter().any(|name| name.starts_with(start)) {
                arguments.push(only);
            }
        }

        arguments.extend(["--", address]);

        let all: Vec<_> = names.iter().flat_map(|name| [name.clone(), peeled(name)]).collect();

        arguments.extend(all.iter().map(String::as_str));

        let answer = self.reach(address, &arguments, MOST_LIST_BYTES)?;
        let answer = String::from_utf8(answer).map_err(|_| GitError::Unreadable)?;

        // It also gives longer names with the same end.
        let found: HashMap<_, _> = answer
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(id, name)| (name, id))
            .collect();

        let mut commits = names.into_iter().filter_map(|name| {
            let id = found.get(peeled(&name).as_str()).or_else(|| found.get(name.as_str()))?;

            Some(Commit { revision: (*id).to_owned(), reference: name })
        });

        match (commits.next(), commits.next()) {
            (None, _) => Err(GitError::Unknown(shown(name))),
            (Some(commit), None) => Ok(commit),
            (Some(_), Some(_)) => Err(GitError::Both(shown(name))),
        }
    }

    fn first(&self, address: &str) -> Result<Commit, GitError> {
        let arguments = ["ls-remote", "--quiet", "--symref", "--", address, "HEAD"];
        let answer = self.reach(address, &arguments, MOST_LIST_BYTES)?;
        let answer = String::from_utf8(answer).map_err(|_| GitError::Unreadable)?;

        let mut revision = None;
        let mut reference = "HEAD";

        for (what, name) in answer.lines().filter_map(|line| line.split_once('\t')) {
            if name != "HEAD" {
                continue;
            }

            match what.strip_prefix("ref: ") {
                Some(branch) => reference = branch,
                None => revision = Some(what),
            }
        }

        let revision = revision.ok_or(GitError::Empty)?;

        Ok(Commit { revision: revision.to_owned(), reference: shown(reference) })
    }

    /// Gets the files of one commit, or those of a folder in it. Nothing of them reaches the disk under its own
    /// name.
    pub fn take(&self, place: Place<'_>, take: &Take) -> Result<Taken, GitError> {
        let Place { git: address, revision, folder } = place;

        self.run(&["init", "--quiet", "--bare", "--template=", "."], Vec::new(), 0)?;

        self.reach(
            address,
            &[
                "fetch",
                "--quiet",
                "--depth=1",
                "--no-tags",
                "--no-recurse-submodules",
                "--",
                address,
                revision,
            ],
            0,
        )?;

        let tree = match folder {
            None => revision.to_owned(),
            Some(folder) => self.tree(revision, folder)?,
        };

        let list = self.run(
            &["ls-tree", "-r", "-z", "--long", "--full-tree", &tree],
            Vec::new(),
            MOST_LIST_BYTES,
        );

        // A few small folders inside of each other can stand for more files than there is room for.
        let list = list.map_err(|error| match error {
            GitError::Unreadable => GitError::Endless,
            error => error,
        })?;

        let (entries, mut left) = chosen(&list, take)?;

        let wanted: String = entries.iter().map(|entry| format!("{}\n", entry.id)).collect();
        let most = entries.iter().map(|entry| entry.bytes + MOST_NAME_BYTES).sum();
        let contents = self.run(&["cat-file", "--batch"], wanted.into_bytes(), most)?;

        let mut texts = BTreeMap::new();
        let mut rest = contents.as_slice();

        for Entry { bytes, path, .. } in entries {
            let content = next(&mut rest, bytes).ok_or(GitError::Unreadable)?;

            match text(content) {
                Ok(text) => {
                    texts.insert(path, text.to_owned());
                }

                Err(why) => left.push(Left { what: path, why: why.to_owned() }),
            }
        }

        left.truncate(MOST_LEFT);

        Ok(Taken { texts, left })
    }

    /// The ID of a folder in a commit, whose files then have paths that start there.
    fn tree(&self, revision: &str, folder: &str) -> Result<String, GitError> {
        let missing = || GitError::Folder(shown(folder));

        // One more line would ask for something else.
        if folder.contains('\n') {
            return Err(missing());
        }

        let wanted = format!("{revision}:{folder}\n").into_bytes();
        let answer = self.run(&["cat-file", "--batch-check"], wanted, MOST_SAID_BYTES)?;
        let answer = String::from_utf8(answer).map_err(|_| GitError::Unreadable)?;

        // It says `ID TYPE SIZE`, or repeats the name, in which `tree` can be a word, and that it is missing.
        match answer.trim_end().split(' ').collect::<Vec<_>>()[..] {
            [id, "tree", _] if id.bytes().all(|byte| byte.is_ascii_hexdigit()) => Ok(id.to_owned()),
            _ => Err(missing()),
        }
    }

    /// Runs a command that needs the server. Only a server that asks for a login gets the one that Git has
    /// saved for it, so a public repository never hears who asks.
    fn reach(&self, address: &str, arguments: &[&str], most: usize) -> Result<Vec<u8>, GitError> {
        match self.run(arguments, Vec::new(), most) {
            Err(GitError::Login) if address.starts_with("https://") => {}
            answer => return answer,
        }

        let login = Login::saved(self.program, self.folder, address)?
            .ok_or_else(|| GitError::NoLogin(address.to_owned()))?;

        let answer =
            self.run_as(Some(&login), arguments, Vec::new(), most).map_err(
                |error| match error {
                    GitError::Login => GitError::WrongLogin(address.to_owned()),
                    error => error,
                },
            )?;

        // A server can put it into the name of a branch, which people see.
        if login.is_in(&String::from_utf8_lossy(&answer)) {
            return Err(GitError::Unreadable);
        }

        Ok(answer)
    }

    fn run(&self, arguments: &[&str], input: Vec<u8>, most: usize) -> Result<Vec<u8>, GitError> {
        self.run_as(None, arguments, input, most)
    }

    fn run_as(
        &self,
        login: Option<&Login>,
        arguments: &[&str],
        input: Vec<u8>,
        most: usize,
    ) -> Result<Vec<u8>, GitError> {
        let mut command = prepared(self.program, &SETTINGS, &ENVIRONMENT);

        // The folder of whoever runs Keela can be a repository itself, and is none of its business.
        command.current_dir(self.folder).arg("--git-dir=.").args(arguments);

        command
            .env("GIT_ALLOW_PROTOCOL", "https:ssh")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_SSH_COMMAND", SSH)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ALLOC_LIMIT", MOST_AT_ONCE)
            // The words of an error decide about the advice.
            .env("LC_ALL", "C");

        // On Windows, only the settings of the system say where the certificates are.
        if cfg!(not(windows)) {
            command.env("GIT_CONFIG_NOSYSTEM", "1").env("HOME", self.folder);
        }

        if let Some(login) = login {
            login.give_to(&mut command);
        }

        let limits = Limits {
            until: Instant::now() + PATIENCE,
            most_memory: Some(MOST_MEMORY),
            most_output: most,
            most_said: MOST_SAID_BYTES,
            keeps_end: false,
        };

        let is_small = || size_of(self.folder) <= MOST_BYTES;
        let Ended { status, output, said } = finished(&mut command, input, &limits, is_small)?;

        if status.success() { Ok(output) } else { Err(failed(&said, login)) }
    }
}

/// The files that count, whose contents together have a limit before anything is read.
fn chosen<'a>(list: &'a [u8], take: &Take) -> Result<(Vec<Entry<'a>>, Vec<Left>), GitError> {
    let mut entries: BTreeMap<String, Entry<'a>> = BTreeMap::new();
    let mut left = Vec::new();
    let mut bytes = 0;

    for line in list.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
        let entry = entry(line).ok_or(GitError::Unreadable)?;

        if !entry.path.ends_with(take.ending) {
            continue;
        }

        let why = match entry.mode {
            "120000" => Some("it is a link"),
            "160000" => Some("it is another repository"),
            _ if !(take.is_usable)(&entry.path) => Some("no `use` can name it"),
            _ if entry.bytes > take.most_file_bytes => Some("it is too large"),
            _ => None,
        };

        if let Some(why) = why {
            if left.len() < MOST_LEFT {
                left.push(Left { what: entry.path, why: why.to_owned() });
            }

            continue;
        }

        bytes += entry.bytes;

        if bytes > take.most_bytes {
            return Err(GitError::Long(take.most_bytes));
        }

        if entries.len() == take.most_files {
            return Err(GitError::Many(take.most_files));
        }

        if let Some(entry) = entries.insert(entry.path.clone(), entry) {
            return Err(GitError::Twice(entry.path));
        }
    }

    Ok((entries.into_values().collect(), left))
}

/// Reads `MODE TYPE ID SIZE<tab>PATH`. Something that is no file has a dash for its size.
fn entry(line: &[u8]) -> Option<Entry<'_>> {
    let tab = line.iter().position(|byte| *byte == b'\t')?;
    let (about, path) = (str::from_utf8(&line[..tab]).ok()?, &line[tab + 1..]);

    let mut about = about.split_ascii_whitespace();
    let (mode, _, id, bytes) = (about.next()?, about.next()?, about.next()?, about.next()?);

    // One that is no text keeps no usable name, so it does not matter how it looks here.
    let path = String::from_utf8_lossy(path).into_owned();

    Some(Entry { mode, id, bytes: bytes.parse().unwrap_or(0), path })
}

/// Reads `ID TYPE SIZE`, a new line, so many bytes, and another new line.
fn next<'a>(rest: &mut &'a [u8], bytes: usize) -> Option<&'a [u8]> {
    let end = rest.iter().position(|byte| *byte == b'\n')?;
    let about = str::from_utf8(&rest[..end]).ok()?;

    if about.rsplit(' ').next()?.parse() != Ok(bytes) {
        return None;
    }

    let (content, after) = rest[end + 1..].split_at_checked(bytes)?;

    *rest = after.strip_prefix(b"\n")?;

    Some(content)
}

fn text(content: &[u8]) -> Result<&str, &'static str> {
    let text = str::from_utf8(content).map_err(|_| "it is not text")?;

    // Git LFS keeps the file elsewhere, and only this in its place.
    if text.starts_with("version https://git-lfs.github.com/spec/") {
        return Err("it is in Git LFS, which Keela does not use");
    }

    Ok(text)
}

/// Why Git ended with a failure, and what somebody can do.
fn failed(said: &[u8], login: Option<&Login>) -> GitError {
    let said = String::from_utf8_lossy(said);

    let has = |words: &[&str]| words.iter().any(|word| said.contains(word));

    if has(&["Out of memory", "out of memory", "Cannot allocate memory"]) {
        return GitError::Memory;
    }

    if has(&["could not read Username", "Authentication failed"]) {
        return GitError::Login;
    }

    let help = if login.is_some() && has(&["error: 403", "not found"]) {
        "The login that Git has saved may not read it, or there is no such repository"
    } else if has(&["Host key verification failed"]) {
        "This computer does not know that one yet. Connect to it once with `ssh`, and compare its key"
    } else if has(&["Permission denied"]) {
        "Look whether your key for SSH is loaded, with `ssh-add -l`"
    } else if has(&["error: 301", "error: 302", "error: 307", "error: 308"]) {
        "The repository is elsewhere now. Open the address in a browser, and use the one it leads to"
    } else if has(&["not our ref", "unadvertised object", "couldn't find remote ref"]) {
        "The repository has no such commit any more, or its server gives out only branches and tags"
    } else if has(&["over limit"]) {
        "Something in it is too large. Keep the setup in a repository of its own"
    } else {
        "Look whether the address is right, and whether you are online"
    };

    let mut lines = said.lines().filter(|line| !line.trim().is_empty());

    // The cause stands between advice for somebody who runs Git, and greetings of the server.
    let cause = lines
        .clone()
        .find(|line| line.starts_with("fatal: ") && !line.contains("Could not read from remote"))
        .or_else(|| lines.clone().find(|line| line.starts_with("ssh: ")))
        .or_else(|| lines.next())
        .unwrap_or("nothing");

    // A server can send back what it got.
    let cause = if login.is_some_and(|login| login.is_in(cause)) { "nothing" } else { cause };

    let line = cause.trim().trim_start_matches("fatal: ");

    GitError::Failed { said: shown(line.trim_end_matches('.')), help }
}

fn shown(text: &str) -> String {
    printable(&text.chars().take(MOST_SHOWN).collect::<String>())
}

/// How much is in a folder. Something that goes away in the meantime counts nothing.
fn size_of(folder: &Path) -> u64 {
    let mut folders: Vec<PathBuf> = vec![folder.to_owned()];
    let mut bytes = 0;

    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(found) if found.is_dir() => folders.push(entry.path()),
                Ok(found) => bytes += found.len(),

                Err(_) => {}
            }
        }
    }

    bytes
}

/// Git with nothing of whoever runs Keela but these variables, and with settings that win over all others.
pub(crate) fn prepared(
    program: impl AsRef<OsStr>,
    settings: &[&str],
    environment: &[&str],
) -> Command {
    let mut command = Command::new(program);

    for setting in settings {
        command.args(["-c", setting]);
    }

    command.env_clear();

    for name in environment {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }

    // There is nobody whom it could ask.
    command.env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// Runs it to its end, whatever that is.
pub(crate) fn finished(
    command: &mut Command,
    input: Vec<u8>,
    limits: &Limits,
    is_fine: impl Fn() -> bool,
) -> Result<Ended, GitError> {
    // Whoever ends Keela ends it too.
    crate::group::watch();

    let running = Running::start_with(command, input, limits.most_memory).map_err(|error| {
        match error.kind() {
            ErrorKind::NotFound => GitError::Missing,
            _ => GitError::Start(error),
        }
    })?;

    running.finish(limits, is_fine).map_err(|error| match error {
        Unended::Slow => GitError::Slow,
        Unended::Long => GitError::Unreadable,
        Unended::Refused => GitError::Large,
        Unended::Large => GitError::Memory,
        Unended::Lost(error) => GitError::Start(error),
    })
}

/// The name under which the system finds Git.
pub(crate) fn program() -> &'static OsStr {
    OsStr::new("git")
}
