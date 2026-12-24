//! What a program may do outside of itself, and the one place that decides it.

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use cap_std::ambient_authority;
use cap_std::fs::Dir;
use keela_target::Grant;
use serde::{Deserialize, Serialize};

use crate::areas::{Area, Counts, Spot};
use crate::exposed::changed_by;
use crate::hosts::Hosts;
use crate::paths::plain_form;

/// As many as Linux follows before it calls them endless.
const MOST_LINKS: usize = 40;

/// What a program asks for, as it stands in its source. It gets nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    /// Files, and folders with everything in them. A path begins where the program runs, unless it
    /// is a whole one.
    pub read: Vec<String>,
    pub write: Vec<String>,
    /// Commands, by a name that is looked for like in a terminal, or by a path.
    pub run: Vec<String>,
    /// Hosts, whose certificates are checked.
    pub connect: Vec<String>,
    pub connect_unverified: Vec<String>,
    /// Targets whose agents it can ask.
    pub ask: Vec<String>,

    /// What each agent may do that it is known to ask, on each of its targets, with the first choice first. A
    /// person was shown this, so an agent that may do more is not asked.
    pub agents: Vec<Vec<Grant>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Write,
}

/// A place that somebody asks for, with where it really is.
#[derive(Debug)]
pub struct Asked {
    /// What the program can do there.
    pub what: &'static str,
    /// As it stands in the source.
    pub path: String,
    /// The whole path, and nothing else done to it.
    pub written: PathBuf,
    /// The same after all links, unless that cannot be found out.
    pub real: io::Result<PathBuf>,
}

/// The permissions of a running program, with the places they stand for.
#[derive(Debug)]
pub(crate) struct Reach {
    /// The folder in which the program runs, when there is one.
    folder: io::Result<PathBuf>,
    read: Vec<Asked>,
    write: Vec<Asked>,
    run: Vec<Asked>,
    /// What its agents may do.
    agents: Vec<Grant>,
    pub hosts: Arc<Hosts>,
}

/// A file or folder that the program may use.
#[derive(Debug)]
pub(crate) struct Place {
    /// An open folder above it. What is opened from there cannot leave it, even when somebody
    /// exchanges a folder for a link in the meantime.
    pub above: Dir,
    /// The way from there.
    pub path: PathBuf,
    /// Whether a permission names exactly this, and not something around it.
    pub is_named: bool,
}

/// Why a program cannot use a path.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// It has no permission for the place, or for the one that a link on the way names. Nothing says
    /// whether anything is there.
    Forbidden(Option<PathBuf>),
    Failed(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

impl Permissions {
    pub fn is_empty(&self) -> bool {
        // Without a target that can be asked, what the agents may do counts for nothing.
        let Self { read, write, run, connect, connect_unverified, ask, agents: _ } = self;

        [read, write, run, connect, connect_unverified, ask].iter().all(|list| list.is_empty())
    }

    /// Every place that the program asks for, seen from a folder, with the most dangerous first. The agents are not
    /// here, because they are no places.
    pub fn asked(&self, folder: &Path) -> Vec<Asked> {
        let places = self.listed().map(|(kind, what, path)| match kind {
            Kind::File => ask(what, folder, path),
            Kind::Command => ask_to_run(what, folder, path),
            Kind::Host => ask_to_connect(what, path),
        });

        places.collect()
    }

    /// What a program may do and with what, in words for people. Nothing is looked up, so it is the
    /// same on every computer. The agents are not here either.
    pub fn list(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.listed().map(|(_, what, path)| (what, path))
    }

    fn listed(&self) -> impl Iterator<Item = (Kind, &'static str, &str)> {
        let read = self.read.iter().map(|path| (Kind::File, "read", path));
        let write = self.write.iter().map(|path| (Kind::File, "write and remove", path));
        let run = self.run.iter().map(|name| (Kind::Command, "run", name));

        let connect = self.connect.iter().map(|host| {
            let is_encrypted = !host.starts_with("http://");

            (
                Kind::Host,
                if is_encrypted { "connect to" } else { "connect without encryption to" },
                host,
            )
        });

        let unverified = self
            .connect_unverified
            .iter()
            .map(|host| (Kind::Host, "connect without checking who answers to", host));

        // What stands first is read, and what stands last perhaps not.
        run.chain(write)
            .chain(unverified)
            .chain(connect)
            .chain(read)
            .map(|(kind, what, path)| (kind, what, path.as_str()))
    }
}

enum Kind {
    File,
    Command,
    Host,
}

fn ask(what: &'static str, folder: &Path, path: &str) -> Asked {
    let written = plain(&folder.join(path));

    Asked { what, path: path.to_owned(), real: real(&written), written }
}

/// A command keeps the links on its way, because some look at the name they were called by.
fn ask_to_run(what: &'static str, folder: &Path, name: &str) -> Asked {
    let written = plain(&folder.join(name));
    let real = if is_path(name) { Ok(written.clone()) } else { search(name) };

    Asked { what, path: name.to_owned(), written, real }
}

/// A host is no place on this machine, so it leads to nothing but itself.
fn ask_to_connect(what: &'static str, host: &str) -> Asked {
    let itself = PathBuf::from(host);

    Asked { what, path: host.to_owned(), written: itself.clone(), real: Ok(itself) }
}

fn is_path(name: &str) -> bool {
    name.contains('/') || cfg!(windows) && name.contains('\\')
}

/// Looks for a command in the folders that the system has for them, and never in the one where the
/// program runs, because whoever wrote that folder did not have to be trusted.
pub(crate) fn search(name: &str) -> io::Result<PathBuf> {
    // `C:tool` means the current folder of a drive, whatever it is joined to.
    if cfg!(windows) && name.contains(':') {
        return Err(ErrorKind::NotFound.into());
    }

    program_folders()
        .iter()
        .flat_map(|folder| names_of(name).map(move |name| folder.join(name)))
        .find(|path| can_run(path))
        .ok_or_else(|| ErrorKind::NotFound.into())
}

/// The folders of `PATH`, in the form that every program can use. One without a whole path would be another one for each
/// folder that something runs in.
pub(crate) fn program_folders() -> Vec<PathBuf> {
    let folders = std::env::var_os("PATH").unwrap_or_default();

    std::env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| plain_form(&folder))
        .collect()
}

#[cfg(unix)]
fn names_of(name: &str) -> impl Iterator<Item = String> {
    std::iter::once(name.to_owned())
}

/// A command has an ending on Windows, which people leave out.
#[cfg(not(unix))]
fn names_of(name: &str) -> impl Iterator<Item = String> {
    let endings: &[&str] = if Path::new(name).extension().is_some() {
        &["", ".exe", ".com", ".cmd", ".bat"]
    } else {
        &[".exe", ".com", ".cmd", ".bat"]
    };

    endings.iter().map(move |ending| format!("{name}{ending}"))
}

#[cfg(unix)]
fn can_run(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    path.metadata().is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_run(path: &Path) -> bool {
    path.is_file()
}

/// The folder in which everything begins.
pub fn working_folder() -> io::Result<PathBuf> {
    std::env::current_dir()
        .and_then(|folder| folder.canonicalize())
        .map(|folder| plain_form(&folder))
}

impl Reach {
    /// Finds the places once, before the program does anything, so that nothing it does later can
    /// make a permission mean another place.
    pub fn new(permissions: &Permissions) -> Self {
        // Such a program can also run in a folder that is not there any more.
        if permissions.is_empty() {
            return Self {
                folder: Ok(PathBuf::new()),
                read: Vec::new(),
                write: Vec::new(),
                run: Vec::new(),
                agents: Vec::new(),
                hosts: Arc::default(),
            };
        }

        let folder = working_folder();

        let places = |paths: &[String]| {
            let folder = folder.as_ref().ok()?;

            Some(paths.iter().map(|path| ask("", folder, path)).collect())
        };

        let read = places(&permissions.read).unwrap_or_default();
        let write = places(&permissions.write).unwrap_or_default();

        let run = folder.as_ref().map_or_else(
            |_| Vec::new(),
            |folder| permissions.run.iter().map(|name| ask_to_run("", folder, name)).collect(),
        );

        let hosts = Hosts::new(&permissions.connect, &permissions.connect_unverified);

        let agents = permissions.agents.concat();

        Self { folder, read, write, run, agents, hosts: Arc::new(hosts) }
    }

    /// The folder in which the program runs, and everything that it starts.
    pub fn folder(&self) -> io::Result<&Path> {
        self.folder.as_deref().map_err(|error| error.kind().into())
    }

    /// Whether the program can read, or it or one of its agents can change, a folder that Keela makes with such a name.
    pub fn can_reach(&self, folder: &Path, name: &str) -> bool {
        let Ok(work) = &self.folder else {
            return true;
        };

        let spot = Spot::new(folder, Counts::Beginning(name.to_owned()));

        // A place that was not there when the program began, or closed to its user, stays without use for it: `find`
        // goes only to where a path led then. That holds also when something appears there later in the same run. A
        // path whose end alone is missing is no such place, because it leads somewhere already.
        let is_usable = |asked: &&Asked| {
            !asked.real.as_ref().is_err_and(|error| {
                matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::PermissionDenied
                )
            })
        };

        let used: Vec<_> = self.read.iter().chain(&self.write).filter(is_usable).collect();
        let own = used.iter().map(|asked| Area::of(work, &asked.path));
        let of_agents = self.agents.iter().flat_map(|grant| changed_by(grant, work));

        // A link can lead elsewhere now than when the program began, and files still go to where it led then.
        let first = used.iter().map(|asked| {
            asked.real.as_ref().map_or_else(|_| Area::unknown(), |real| Area::at(real))
        });

        own.chain(of_agents).chain(first).any(|area| spot.is_reached(&area))
    }

    /// Finds a command, and the folder it runs in.
    pub fn command(&self, name: &str) -> Result<(&Path, &Path), Refusal> {
        let folder = self.folder()?;

        // It stands in the program as it stands in the list, so nothing has to be compared but that.
        let Some(asked) = self.run.iter().find(|asked| asked.path == name) else {
            return Err(Refusal::Forbidden(None));
        };

        match &asked.real {
            Ok(real) => Ok((real, folder)),
            Err(error) => Err(Refusal::Failed(error.kind().into())),
        }
    }

    /// Finds what a path leads to, with all links on the way.
    pub fn find(&self, access: Access, path: &str) -> Result<Place, Refusal> {
        let whole = self.whole(access, path)?;

        self.place(access, self.resolved(access, &whole)?, &whole)
    }

    /// Like [`find`](Self::find), except that a link at the end is what is meant, and not where it
    /// leads.
    pub fn find_itself(&self, access: Access, path: &str) -> Result<Place, Refusal> {
        let whole = self.whole(access, path)?;

        let (Some(above), Some(name)) = (whole.parent(), whole.file_name()) else {
            return Err(Refusal::Failed(ErrorKind::InvalidInput.into()));
        };

        self.place(access, self.resolved(access, above)?.join(name), &whole)
    }

    /// Refuses a path that cannot be allowed before anything looks at it. Otherwise the answer would
    /// tell what is there, and on Windows, looking can already reach another machine.
    fn whole(&self, access: Access, path: &str) -> Result<PathBuf, Refusal> {
        if path.is_empty() {
            return Err(Refusal::Failed(ErrorKind::InvalidInput.into()));
        }

        let folder = self.folder()?;

        // With its `..` left in, a path could ask about folders that it only passes.
        let whole = plain(&folder.join(path));

        if self.can_allow(access, &whole) { Ok(whole) } else { Err(Refusal::Forbidden(None)) }
    }

    /// Whether a path stands for something that is allowed, before its links are followed.
    fn can_allow(&self, access: Access, path: &Path) -> bool {
        self.allowed(access).iter().any(|root| {
            path.starts_with(&root.written)
                || root.real.as_ref().is_ok_and(|real| path.starts_with(real))
        })
    }

    /// Follows the links of a path. One that leads out of what is allowed is refused in the same way
    /// whatever is there, because the difference would tell a program what it may not see.
    fn resolved(&self, access: Access, path: &Path) -> Result<PathBuf, Refusal> {
        let found = real(path);
        let roots = self.allowed(access).iter().filter_map(|root| root.real.as_ref().ok());

        if found.as_ref().is_ok_and(|found| roots.into_iter().any(|root| found.starts_with(root))) {
            return Ok(found?);
        }

        match self.way_out(access, path) {
            Some(outside) => Err(Refusal::Forbidden(Some(outside))),
            None => Ok(found?),
        }
    }

    /// The first path that is not allowed when the links are followed one by one. Nothing outside of
    /// what is allowed is looked at.
    fn way_out(&self, access: Access, path: &Path) -> Option<PathBuf> {
        let mut path = path.to_owned();

        for step in 0..MOST_LINKS {
            if !self.can_allow(access, &path) {
                return (step > 0).then_some(path);
            }

            let (root, rest) = self.allowed(access).iter().find_map(|root| {
                let real = root.real.as_ref().ok()?;
                let rest = path.strip_prefix(&root.written).or_else(|_| path.strip_prefix(real));

                Some((real, rest.ok()?))
            })?;

            path = after_link(root, rest)?;
        }

        None
    }

    fn allowed(&self, access: Access) -> &[Asked] {
        match access {
            Access::Read => &self.read,
            Access::Write => &self.write,
        }
    }

    fn place(&self, access: Access, real: PathBuf, written: &Path) -> Result<Place, Refusal> {
        let allowed = self.allowed(access);

        let roots = allowed.iter().filter_map(|root| root.real.as_ref().ok());

        let Some(root) = roots.into_iter().find(|root| real.starts_with(root)) else {
            // The permission is there, and only its place was not when the program began.
            let lost = allowed.iter().find(|root| written.starts_with(&root.written));

            return Err(match lost.and_then(|root| root.real.as_ref().err()) {
                Some(error) => Refusal::Failed(error.kind().into()),
                None => Refusal::Forbidden(None),
            });
        };

        // The place itself can be what is allowed, and then the folder around it is opened.
        let is_named = real == *root;
        let outer = if is_named { root.parent().unwrap_or(root) } else { root };

        // What is allowed does not have to be there yet.
        let existing = outer.ancestors().find(|folder| folder.is_dir()).unwrap_or(outer);
        let path = real.strip_prefix(existing).unwrap_or(&real);

        Ok(Place {
            above: Dir::open_ambient_dir(existing, ambient_authority())?,
            path: if path.as_os_str().is_empty() { PathBuf::from(".") } else { path.to_owned() },
            is_named,
        })
    }
}

/// The path that the first link below a folder makes of a way from there, if there is a link.
fn after_link(folder: &Path, way: &Path) -> Option<PathBuf> {
    let mut known = folder.to_owned();
    let mut rest = way.components();

    while let Some(part) = rest.next() {
        let next = known.join(part);

        if let Ok(target) = next.read_link() {
            return Some(plain(&known.join(plain_form(&target)).join(rest.as_path())));
        }

        known = next;
    }

    None
}

/// A path, and what each link on the way makes of it. Whoever can change one of them can lead it elsewhere.
pub(crate) fn steps(path: &Path) -> Vec<PathBuf> {
    let mut steps = vec![path.to_owned()];

    for _ in 0..MOST_LINKS {
        let last = &steps[steps.len() - 1];
        let root = last.ancestors().last().unwrap_or(last);

        let Some(next) = last.strip_prefix(root).ok().and_then(|way| after_link(root, way)) else {
            break;
        };

        steps.push(next);
    }

    steps
}

/// A path that begins in a folder, unless it is a whole one.
pub(crate) fn whole(folder: &Path, path: &str) -> PathBuf {
    plain(&folder.join(path))
}

/// A path that is always in a folder, or that folder. An empty part, as in `~//x`, would begin at the root.
pub(crate) fn below(folder: &Path, path: &str) -> PathBuf {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };

    let names: Vec<_> = path.split(separators).filter(|name| !matches!(*name, "" | ".")).collect();

    whole(folder, &names.join("/"))
}

/// Where a path leads, with all links on the way. Its end does not have to be there.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let mut known = path;
    let mut missing: Vec<OsString> = Vec::new();

    loop {
        let error = match known.canonicalize() {
            Ok(real) => {
                let mut real = plain_form(&real);

                real.extend(missing.iter().rev());

                return Ok(real);
            }

            Err(error) => error,
        };

        // A link to something that is not there would be followed by whatever writes to it.
        let is_missing = error.kind() == ErrorKind::NotFound && known.symlink_metadata().is_err();

        match (known.parent(), known.file_name()) {
            (Some(parent), Some(name)) if is_missing => {
                missing.push(name.to_owned());
                known = parent;
            }

            _ => return Err(error),
        }
    }
}

/// A path without `.` and `..`, as if there were no links.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();

    for part in path.components() {
        match part {
            Component::CurDir => {}

            Component::ParentDir => {
                plain.pop();
            }

            part => plain.push(part),
        }
    }

    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_has_one_way_to_be_written() {
        assert_eq!(plain(Path::new("/a/./b/../../../c")), Path::new("/c"));
    }

    /// Nothing can be read or written there in the whole run, so it is no reason to refuse an agent.
    #[cfg(unix)]
    #[test]
    fn a_place_without_use_reaches_nothing() {
        use std::fs;
        use std::os::unix::fs::{PermissionsExt, symlink};

        let folder = crate::folders::Temporary::new("reach").unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let calls = folder.join("calls");
        let closed = folder.join("closed");

        for made in [&calls, &closed] {
            fs::create_dir(made).unwrap();
        }

        fs::write(folder.join("file"), "").unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        symlink("calls/keela-ask-later/x", folder.join("nowhere")).unwrap();
        symlink("ring", folder.join("ring")).unwrap();
        symlink("calls", folder.join("link")).unwrap();

        // Nothing is closed to an administrator.
        let is_closed = fs::read_dir(&closed).is_err();

        for (path, wanted) in [
            ("nowhere", false),
            ("file/inside", false),
            ("missing", false),
            ("ring", true),
            ("link", true),
            ("calls/keela-ask-7", true),
        ]
        .into_iter()
        .chain(is_closed.then_some(("closed/inside", false)))
        {
            for access in [Access::Read, Access::Write] {
                let path = folder.join(path).to_str().unwrap().to_owned();
                let mut permissions = Permissions::default();

                match access {
                    Access::Read => permissions.read.push(path.clone()),
                    Access::Write => permissions.write.push(path.clone()),
                }

                let reach = Reach::new(&permissions);

                assert_eq!(reach.can_reach(&calls, "keela-ask-"), wanted, "{path}");
            }
        }

        // The reason why this is safe: what appears later cannot be used either.
        let nowhere = folder.join("nowhere").to_str().unwrap().to_owned();
        let reach =
            Reach::new(&Permissions { read: vec![nowhere.clone()], ..Permissions::default() });

        fs::create_dir(calls.join("keela-ask-later")).unwrap();
        fs::write(calls.join("keela-ask-later/x"), "").unwrap();

        assert!(reach.find(Access::Read, &nowhere).is_err());
        assert!(!reach.can_reach(&calls, "keela-ask-"));

        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_path_that_cannot_be_allowed_is_not_looked_at() {
        let permissions = Permissions { read: vec!["src".to_owned()], ..Permissions::default() };
        let reach = Reach::new(&permissions);

        // All of these are there in some way, and nothing tells how.
        for path in ["Cargo.toml", "Cargo.toml/inside", "src/../Cargo.toml", "/", "//there/notes"] {
            let refusal = reach.find(Access::Read, path).unwrap_err();

            assert!(matches!(refusal, Refusal::Forbidden(None)), "{path}: {refusal:?}");
        }

        assert!(reach.find(Access::Read, "src/lib.rs").is_ok());
        assert!(matches!(reach.find(Access::Write, "src/lib.rs"), Err(Refusal::Forbidden(None))));
    }
}
