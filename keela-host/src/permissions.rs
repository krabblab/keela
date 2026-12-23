//! What a program may do outside of itself, and the one place that decides it.

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use cap_std::ambient_authority;
use cap_std::fs::Dir;
use serde::{Deserialize, Serialize};

/// What a program asks for, as it stands in its source. It gets nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    /// Files, and folders with everything in them. A path begins where the program runs, unless it
    /// is a whole one.
    pub read: Vec<String>,
    pub write: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Write,
}

/// The permissions of a running program, with the places they stand for.
#[derive(Debug)]
pub(crate) struct Reach {
    /// The folder in which the program runs, when there is one.
    folder: io::Result<PathBuf>,
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

/// A file or folder that the program may use.
#[derive(Debug)]
pub(crate) struct Place {
    /// An open folder above it. What is opened from there cannot leave it, even when somebody
    /// exchanges a folder for a link in the meantime.
    pub above: Dir,
    /// The way from there.
    pub path: PathBuf,
}

/// Why a program cannot use a path.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// It has no permission for the place, which is somewhere else than the path says when a link
    /// leads there.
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
        self.read.is_empty() && self.write.is_empty()
    }

    /// What the program may do, one line for each path, as in ``read `notes` ``.
    pub fn lines(&self) -> Vec<String> {
        let folder = std::env::current_dir().and_then(|folder| folder.canonicalize()).ok();

        let shown = |path: &String| {
            let whole = folder.as_ref().map(|folder| folder.join(path));
            let real = whole.as_ref().and_then(|whole| real(whole).ok());

            let climbs = Path::new(path).components().any(|part| part == Component::ParentDir);
            let is_plain = !climbs && whole.map(|whole| plain(&whole)) == real;

            // Whoever agrees has to know where a link leads.
            match real {
                Some(real) if !is_plain => format!("`{path}`, which is `{}`", shown_path(&real)),
                Some(_) if path == "." => "everything in this folder".to_owned(),
                Some(_) => format!("`{path}`"),
                None => format!("`{path}`, which cannot be found"),
            }
        };

        [("read", &self.read), ("write and remove", &self.write)]
            .into_iter()
            .flat_map(|(what, paths)| paths.iter().map(move |path| (what, path)))
            .map(|(what, path)| format!("{what} {}", shown(path)))
            .collect()
    }
}

impl Reach {
    /// Finds the places once, before the program does anything, so that nothing it does later can
    /// make a permission mean another place.
    pub fn new(permissions: &Permissions) -> Self {
        // Such a program can also run in a folder that is not there any more.
        if permissions.is_empty() {
            return Self { folder: Ok(PathBuf::new()), read: Vec::new(), write: Vec::new() };
        }

        let folder = std::env::current_dir().and_then(|folder| folder.canonicalize());

        let places = |paths: &[String]| {
            let folder = folder.as_ref().ok()?;

            Some(paths.iter().filter_map(|path| real(&folder.join(path)).ok()).collect())
        };

        let read = places(&permissions.read).unwrap_or_default();
        let write = places(&permissions.write).unwrap_or_default();

        Self { folder, read, write }
    }

    /// Finds what a path leads to, with all links on the way.
    pub fn find(&self, access: Access, path: &str) -> Result<Place, Refusal> {
        let whole = self.whole(access, path)?;

        self.place(access, real(&whole)?, &whole)
    }

    /// Like [`find`](Self::find), except that a link at the end is what is meant, and not where it
    /// leads.
    pub fn find_itself(&self, access: Access, path: &str) -> Result<Place, Refusal> {
        let whole = self.whole(access, path)?;

        let (Some(above), Some(name)) = (whole.parent(), whole.file_name()) else {
            return Err(Refusal::Failed(ErrorKind::InvalidInput.into()));
        };

        self.place(access, real(above)?.join(name), &whole)
    }

    fn whole(&self, access: Access, path: &str) -> Result<PathBuf, Refusal> {
        // Without any permission, there is nothing to find out about the path.
        if self.allowed(access).is_empty() {
            return Err(Refusal::Forbidden(None));
        }

        match &self.folder {
            Ok(folder) => Ok(folder.join(path)),
            Err(error) => Err(Refusal::Failed(error.kind().into())),
        }
    }

    fn allowed(&self, access: Access) -> &[PathBuf] {
        match access {
            Access::Read => &self.read,
            Access::Write => &self.write,
        }
    }

    fn place(&self, access: Access, real: PathBuf, asked: &Path) -> Result<Place, Refusal> {
        let Some(root) = self.allowed(access).iter().find(|root| real.starts_with(root)) else {
            return Err(Refusal::Forbidden((real != plain(asked)).then_some(real)));
        };

        // The place itself can be what is allowed, and then the folder around it is opened.
        let outer = if real == *root { root.parent().unwrap_or(root) } else { root };

        // What is allowed does not have to be there yet.
        let existing = outer.ancestors().find(|folder| folder.is_dir()).unwrap_or(outer);
        let path = real.strip_prefix(existing).unwrap_or(&real);

        Ok(Place {
            above: Dir::open_ambient_dir(existing, ambient_authority())?,
            path: if path.as_os_str().is_empty() { PathBuf::from(".") } else { path.to_owned() },
        })
    }
}

/// Where a path leads, with all links and `..` on the way. Its end does not have to be there.
fn real(path: &Path) -> io::Result<PathBuf> {
    let mut known = path;
    let mut missing: Vec<OsString> = Vec::new();

    loop {
        let error = match known.canonicalize() {
            Ok(mut real) => {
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

/// A path for people. Windows puts `\\?\` before one whose links are resolved.
pub(crate) fn shown_path(path: &Path) -> String {
    let path = path.display().to_string();

    path.strip_prefix(r"\\?\").map_or(path.clone(), str::to_owned)
}
