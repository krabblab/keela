//! Which files with a secret of a setup more people can read than somebody would think.
//!
//! It only looks. A computer without Git has no commit that a secret could get into, so nothing is said there. A repository
//! that Git cannot read is something else, because a plan without a warning looks as if all was well.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::apply::gets_secret;
use crate::elsewhere::{Folders, nearest, real_path};
use crate::git::{self, GitError};
use crate::plan::Plan;
use crate::process::Limits;

/// How long all questions to Git can take together. Each one only looks into an index.
const PATIENCE: Duration = Duration::from_secs(10);

/// The names of a few files come back, and each is one that Keela asked for.
const MOST_BYTES: usize = 1_000_000;

/// A repository can bring settings of its own when it did not come from Git. Those that run a program are off.
const SETTINGS: [&str; 3] = [
    "core.fsmonitor=false",
    "core.hooksPath=/dev/null",
    // Each thread takes room for itself, and the limit of memory counts all of it.
    "index.threads=1",
];

/// What Git needs to start and to find the files that a person never wants to commit.
const ENVIRONMENT: [&str; 11] = [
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
];

/// A file that has a secret of the setup once everything is done.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Exposed {
    pub path: String,
    pub to: Exposure,
    /// The folder, below the one of the setup, whose repository it is about. It is empty for that one, and for a
    /// repository around it.
    pub folder: String,
}

impl Exposed {
    /// The file as it is called in its folder.
    pub fn name(&self) -> &str {
        self.path.strip_prefix(&self.folder).unwrap_or(&self.path).trim_start_matches('/')
    }
}

/// Who can get to the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exposure {
    /// Whoever gets the repository, because the file is in it.
    Tracked,
    /// The same, as soon as somebody adds all files.
    Unignored,
    /// Nobody knows, because Git cannot read its repository.
    Unsure,
    /// Others on this computer.
    Readable,
}

/// Looks at each file in which a setup has a secret, whether something changes there or not.
pub(crate) fn exposed(
    root: &Path,
    elsewhere: &Folders,
    source: &str,
    plan: &Plan,
) -> Vec<Exposed> {
    let has_secret = plan.owned.iter().filter(|owned| owned.source == source);
    let has_secret = has_secret.filter(|owned| !owned.secrets.is_empty());

    let paths: BTreeSet<&str> = has_secret.map(|owned| owned.part.path()).collect();

    if paths.is_empty() {
        return Vec::new();
    }

    let mut found = in_git(root, elsewhere, &paths);

    // One that Keela made is closed again with its next change.
    let is_closed_soon = |path: &str| {
        plan.made.iter().any(|made| made.path == path && made.key.is_empty())
            && gets_secret(plan, path)
    };

    let open = paths.iter().filter(|path| !is_closed_soon(path) && is_open(&real_path(root, elsewhere, path)));

    found.extend(open.map(|path| Exposed {
        path: (*path).to_owned(),
        to: Exposure::Readable,
        folder: String::new(),
    }));
    found.sort();

    found
}

/// Asks each repository about its own files. One can be inside of another, and that one knows nothing about them.
fn in_git(root: &Path, elsewhere: &Folders, paths: &BTreeSet<&str>) -> Vec<Exposed> {
    let mut repositories: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

    for path in paths {
        if let Some(folder) = repository_of(root, elsewhere, path) {
            repositories.entry(folder).or_default().push(path);
        }
    }

    let until = Instant::now() + PATIENCE;

    let found =
        repositories.into_iter().flat_map(|(folder, paths)| in_one(&real_path(root, elsewhere, folder), folder, &paths, until));

    found.collect()
}

fn is_repository(folder: &Path) -> bool {
    folder.join(".git").symlink_metadata().is_ok()
}

/// The folder below `root` with the nearest repository above a file. It is empty when that one is `root`, or around it.
/// For a folder that is somewhere else, it is that folder when the repository is around it.
fn repository_of<'p>(root: &Path, elsewhere: &Folders, path: &'p str) -> Option<&'p str> {
    let (top, real) = match nearest(elsewhere, path) {
        Some((usual, real, _)) => (&path[..usual.len()], real),
        None => ("", root),
    };

    let folders = path.rmatch_indices('/').map(|(end, _)| &path[..end]);
    let mut below = folders.take_while(|folder| folder.len() > top.len());
    let inside = below.find(|folder| is_repository(&real_path(root, elsewhere, folder)));

    inside.or_else(|| real.ancestors().any(is_repository).then_some(top))
}

fn in_one(from: &Path, folder: &str, paths: &[&str], until: Instant) -> Vec<Exposed> {
    let all = paths.iter().map(|path| Exposed {
        path: (*path).to_owned(),
        to: Exposure::Unsure,
        folder: folder.to_owned(),
    });

    let all: Vec<_> = all.collect();
    let names: Vec<_> = all.iter().map(Exposed::name).collect();

    let together = exposures(from, &names, until);

    let of = |one: &Exposed| {
        let answer = match &together {
            Ok(found) => Ok(found.get(one.name()).copied()),

            Err(GitError::Missing) => return None,

            // Git says nothing about any file when it cannot say something about one.
            Err(_) => {
                exposures(from, &[one.name()], until).map(|found| found.get(one.name()).copied())
            }
        };

        Some(Exposed { to: answer.unwrap_or(Some(Exposure::Unsure))?, ..one.clone() })
    };

    all.iter().filter_map(of).collect()
}

/// What Git does with each of the files, without those that it leaves alone.
fn exposures(
    from: &Path,
    names: &[&str],
    until: Instant,
) -> Result<BTreeMap<String, Exposure>, GitError> {
    // A name is a name here, and no pattern.
    let question = ["--literal-pathspecs", "ls-files", "-z", "--"];

    let tracked = ask(from, &[&question, names].concat(), Vec::new(), &[0], until)?;
    let untracked: Vec<_> =
        names.iter().filter(|name| !tracked.contains(**name)).copied().collect();

    let mut found: BTreeMap<_, _> =
        tracked.into_iter().map(|name| (name, Exposure::Tracked)).collect();

    if untracked.is_empty() {
        return Ok(found);
    }

    // It ends with 1 when it ignores none of them.
    let question = ["check-ignore", "-z", "--stdin"];
    let ignored = ask(from, &question, untracked.join("\0").into_bytes(), &[0, 1], until)?;

    let unignored = untracked.into_iter().filter(|name| !ignored.contains(*name));

    found.extend(unignored.map(|name| (name.to_owned(), Exposure::Unignored)));

    Ok(found)
}

/// The files that Git names for a question.
fn ask(
    from: &Path,
    arguments: &[&str],
    input: Vec<u8>,
    good: &[i32],
    until: Instant,
) -> Result<BTreeSet<String>, GitError> {
    let mut command = git::prepared(git::program(), &SETTINGS, &ENVIRONMENT);

    // It starts where nobody else can put a program that is called like Git, in case `PATH` has the folder that one is in.
    command.current_dir(from.ancestors().last().unwrap_or(from)).arg("-C").arg(plain(from));
    command.args(arguments);

    // It writes nothing, and reaches no other computer, also not for a file that a repository lacks.
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "");

    let limits = Limits {
        until,
        most_memory: Some(git::MOST_MEMORY),
        most_output: MOST_BYTES,
        most_said: 0,
        keeps_end: false,
    };

    let ended = git::finished(&mut command, input, &limits, || true)?;

    if !ended.status.code().is_some_and(|code| good.contains(&code)) {
        return Err(GitError::Unreadable);
    }

    let names = String::from_utf8(ended.output).map_err(|_| GitError::Unreadable)?;

    Ok(names.split_terminator('\0').map(str::to_owned).collect())
}

/// A folder as Git knows it. It does not take the long form that Windows has for one.
fn plain(folder: &Path) -> PathBuf {
    let text = folder.to_str().and_then(|text| text.strip_prefix(r"\\?\"));

    // The long form of a folder on another computer has a word there, and not a letter.
    match text {
        Some(text) if text.as_bytes().get(1) == Some(&b':') => PathBuf::from(text),
        _ => folder.to_owned(),
    }
}

/// Whether others on this computer can read a file. They need a way through each folder above it, too.
#[cfg(unix)]
fn is_open(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    use crate::trust::is_shared;

    let Ok(file) = path.symlink_metadata() else { return false };

    let Ok(path) = path.canonicalize() else { return false };

    let folders: Vec<_> = path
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
fn is_open(_path: &Path) -> bool {
    false
}
