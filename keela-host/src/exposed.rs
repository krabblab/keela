//! Which files with a secret of a setup more people can read than somebody would think.
//!
//! It only looks, and what it cannot find out it leaves unsaid: a computer without Git has no commit that a secret could
//! get into.

use std::collections::BTreeSet;
use std::env;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::git;
use crate::plan::Plan;
use crate::process::{Limits, Running};

/// How long Git can take to look into its index.
const PATIENCE: Duration = Duration::from_secs(10);

/// The names of a few files come back, and each is one that Keela asked for.
const MOST_BYTES: usize = 1_000_000;

/// A repository can bring settings of its own when it did not come from Git. Those that run a program are off.
const SETTINGS: [&str; 2] = ["core.fsmonitor=false", "core.hooksPath=/dev/null"];

/// What Git needs to start and to find the files that a person never wants to commit.
const ENVIRONMENT: [&str; 12] = [
    "PATH",
    "HOME",
    "XDG_CONFIG_HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "PATHEXT",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "GIT_CEILING_DIRECTORIES",
];

/// A file that has a secret of the setup once everything is done.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Exposed {
    pub path: String,
    pub to: Exposure,
}

/// Who can get to the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exposure {
    /// Whoever gets the repository, because the file is in it.
    Tracked,
    /// The same, as soon as somebody adds all files.
    Unignored,
    /// Others on this computer.
    Readable,
}

/// Looks at each file in which a setup has a secret, whether something changes there or not.
pub(crate) fn exposed(root: &Path, source: &str, plan: &Plan) -> Vec<Exposed> {
    let has_secret = plan.owned.iter().filter(|owned| owned.source == source);
    let has_secret = has_secret.filter(|owned| !owned.secrets.is_empty());

    let paths: BTreeSet<&str> = has_secret.map(|owned| owned.part.path()).collect();

    if paths.is_empty() {
        return Vec::new();
    }

    let mut found = in_git(root, &paths);

    // One that Keela made is closed again with its next change.
    let is_closed_soon = |path: &str| {
        plan.made.iter().any(|made| made.path == path && made.key.is_empty())
            && plan.files.iter().any(|file| file.path == path)
    };

    let open = paths.iter().filter(|path| !is_closed_soon(path) && is_open(root, path));

    found.extend(open.map(|path| Exposed { path: (*path).to_owned(), to: Exposure::Readable }));
    found.sort();

    found
}

fn in_git(root: &Path, paths: &BTreeSet<&str>) -> Vec<Exposed> {
    let is_repository = root.ancestors().any(|folder| folder.join(".git").exists());

    if !is_repository {
        return Vec::new();
    }

    let all: Vec<_> = paths.iter().copied().collect();

    // A name is a name here, and no pattern.
    let question = ["--literal-pathspecs", "ls-files", "-z", "--"];

    // Git ignores no file that it has already, whatever is written about it.
    let Some(tracked) = ask(root, &[&question, all.as_slice()].concat(), &[]) else {
        return Vec::new();
    };

    let names = all.join("\0").into_bytes();
    let Some(ignored) = ask(root, &["check-ignore", "-z", "--stdin"], &names) else {
        return Vec::new();
    };

    let of = |path: &str| match (tracked.contains(path), ignored.contains(path)) {
        (true, _) => Some(Exposure::Tracked),
        (false, false) => Some(Exposure::Unignored),
        (false, true) => None,
    };

    let found =
        all.iter().filter_map(|path| Some(Exposed { path: (*path).to_owned(), to: of(path)? }));

    found.collect()
}

/// The files that Git names for a question, or nothing when it cannot say.
fn ask(root: &Path, arguments: &[&str], input: &[u8]) -> Option<BTreeSet<String>> {
    /// What `git check-ignore` ends with when it ignores none of the files.
    const NONE: i32 = 1;

    let mut command = Command::new(git::program());

    command.current_dir(root);

    for setting in SETTINGS {
        command.args(["-c", setting]);
    }

    command.args(arguments).env_clear();

    for name in ENVIRONMENT {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }

    // It writes nothing, asks nobody, and reaches no other computer, also not for a file that a repository lacks.
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "");

    crate::group::watch();

    let limits = Limits {
        until: Instant::now() + PATIENCE,
        most_memory: None,
        most_output: MOST_BYTES,
        most_said: 0,
        keeps_end: false,
    };

    let running = Running::start_with(&mut command, input.to_vec(), None).ok()?;
    let ended = running.finish(&limits, || true).ok()?;

    if !ended.status.success() && ended.status.code() != Some(NONE) {
        return None;
    }

    let names = String::from_utf8(ended.output).ok()?;

    Some(names.split_terminator('\0').map(str::to_owned).collect())
}

/// Whether others on this computer can read a file. They need a way through each folder above it, too.
#[cfg(unix)]
fn is_open(root: &Path, path: &str) -> bool {
    use std::os::unix::fs::MetadataExt;

    use crate::trust::is_shared;

    let Ok(file) = root.join(path).symlink_metadata() else { return false };

    let Ok(root) = root.canonicalize() else { return false };

    let folders: Vec<_> = root
        .join(path)
        .ancestors()
        .skip(1)
        .filter_map(|folder| folder.symlink_metadata().ok())
        .collect();

    let (mode, group) = (file.mode(), file.gid());

    let is_for_all = mode & 0o004 != 0 && folders.iter().all(|folder| folder.mode() & 0o001 != 0);

    let lets_group_in = |folder: &std::fs::Metadata| {
        folder.mode() & 0o001 != 0 || (folder.mode() & 0o010 != 0 && folder.gid() == group)
    };

    let is_for_group = mode & 0o040 != 0 && is_shared(group) && folders.iter().all(lets_group_in);

    is_for_all || is_for_group
}

/// Files have no such rights there.
#[cfg(not(unix))]
fn is_open(_root: &Path, _path: &str) -> bool {
    false
}
