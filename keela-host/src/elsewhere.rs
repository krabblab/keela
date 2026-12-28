//! Folders of agents that are really somewhere else, as in a repository with the settings of a person.
//!
//! Keela follows no link where it writes, because a link can change or come from somebody else. So a person
//! says once where a folder really is, and everything goes there by that name.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use cap_std::ambient_authority;
use cap_std::fs::{Dir, File, Metadata, OpenOptions, ReadDir};

use crate::permissions::real;
use crate::shells;

/// Each folder by its usual path below the home, with the real one.
pub type Folders = BTreeMap<String, String>;

/// The folder that a setup goes into, with those of its folders that are somewhere else.
#[derive(Debug)]
pub(crate) struct Root {
    folder: Dir,
    elsewhere: Folders,
    /// Those that something was needed from so far. One that is gone only matters to what is in it.
    opened: BTreeMap<String, OnceCell<Result<Dir, String>>>,
    /// The folder of a person, who can say that one of its folders is somewhere else.
    home: Option<PathBuf>,
}

impl Root {
    pub fn open(root: &Path, elsewhere: &Folders) -> io::Result<Self> {
        Ok(Self {
            folder: Dir::open_ambient_dir(root, ambient_authority())?,
            elsewhere: elsewhere.clone(),
            opened: elsewhere.keys().map(|usual| (usual.clone(), OnceCell::new())).collect(),
            home: None,
        })
    }

    pub fn of_home(self, home: Option<PathBuf>) -> Self {
        Self { home, ..self }
    }

    /// What somebody can do about a link in the way.
    pub fn way_around(&self, path: &str) -> String {
        let meant = self.home.as_ref().and_then(|home| {
            let at = usual_path(home, &self.elsewhere, path);
            let real = real(&at).ok().filter(|real| real.is_dir())?;
            let real = real.to_str()?;

            Some(format!(
                ". Put the real folder there. Or, when you made that link and {real} is right, say so with \
                 `keela folder add {} {}`",
                shells::word(path),
                shells::word(real)
            ))
        });

        meant.unwrap_or_else(|| ". Put the real thing there".to_owned())
    }

    /// The open folder that has a path, and the path in there.
    fn at<'p>(&self, path: &'p str) -> io::Result<(&Dir, &'p str)> {
        let Some((usual, noted, rest)) = nearest(&self.elsewhere, path) else {
            return Ok((&self.folder, path));
        };

        // Whoever asks must not take it for a file that is not there.
        let folder = self.opened(usual, noted).map_err(|why| {
            io::Error::other(format!(
                "{why}. Put it back, or say with `keela folder add {} PATH` where it is. If you did not change it, \
                 look who did",
                shells::word(usual)
            ))
        })?;

        Ok((folder, if rest.is_empty() { "." } else { rest }))
    }

    fn opened(&self, usual: &str, noted: &Path) -> Result<&Dir, &str> {
        let opened = self.opened[usual].get_or_init(|| open_itself(usual, noted));

        opened.as_ref().map_err(String::as_str)
    }

    /// Why nobody can look at a path, when the folder is not there that a person named for it.
    pub fn away(&self, path: &str) -> Option<&str> {
        let (usual, noted, _) = nearest(&self.elsewhere, path)?;

        self.opened(usual, noted).err()
    }

    /// The folders above a file from the outside in. It begins with the one that is somewhere else, because nothing has to
    /// be in its usual place.
    pub fn above<'p>(&self, path: &'p str) -> impl Iterator<Item = &'p str> + use<'p> {
        let first = nearest(&self.elsewhere, path).map_or(0, |(usual, ..)| usual.len());
        let ends = path.match_indices('/').map(|(end, _)| end);

        ends.filter(move |end| *end >= first).map(|end| &path[..end])
    }

    pub fn symlink_metadata(&self, path: &str) -> io::Result<Metadata> {
        let (folder, path) = self.at(path)?;

        folder.symlink_metadata(path)
    }

    pub fn metadata(&self, path: &str) -> io::Result<Metadata> {
        let (folder, path) = self.at(path)?;

        folder.metadata(path)
    }

    pub fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }

    pub fn is_dir(&self, path: &str) -> bool {
        self.metadata(path).is_ok_and(|found| found.is_dir())
    }

    pub fn read_dir(&self, path: &str) -> io::Result<ReadDir> {
        let (folder, path) = self.at(path)?;

        folder.read_dir(path)
    }

    pub fn open_file(&self, path: &str) -> io::Result<File> {
        let (folder, path) = self.at(path)?;

        folder.open(path)
    }

    pub fn open_with(&self, path: &str, options: &OpenOptions) -> io::Result<File> {
        let (folder, path) = self.at(path)?;

        folder.open_with(path, options)
    }

    pub fn create_dir(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path)?;

        folder.create_dir(path)
    }

    pub fn remove_dir(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path)?;

        folder.remove_dir(path)
    }

    pub fn remove_file(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path)?;

        folder.remove_file(path)
    }

    /// Gives a file another name in the folder where it is.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let (folder, from) = self.at(from)?;
        let (other, to) = self.at(to)?;

        folder.rename(from, other, to)
    }

    #[cfg(unix)]
    pub fn set_permissions(&self, path: &str, to: cap_std::fs::Permissions) -> io::Result<()> {
        let (folder, path) = self.at(path)?;

        folder.set_permissions(path, to)
    }
}

/// The rest of a path below a folder. It is empty for the folder itself.
fn below<'p>(folder: &str, path: &'p str) -> Option<&'p str> {
    let rest = path.strip_prefix(folder)?;

    if rest.is_empty() { Some(rest) } else { rest.strip_prefix('/') }
}

/// The nearest folder with its usual path that is somewhere else and has a path, and the rest of the path in it.
pub(crate) fn nearest<'e, 'p>(
    elsewhere: &'e Folders,
    path: &'p str,
) -> Option<(&'e str, &'e Path, &'p str)> {
    let found = elsewhere
        .iter()
        .filter_map(|(usual, real)| Some((&**usual, Path::new(real), below(usual, path)?)));

    found.max_by_key(|(usual, ..)| usual.len())
}

/// Where a file or a folder of a setup really is.
pub fn real_path(root: &Path, elsewhere: &Folders, path: &str) -> PathBuf {
    match nearest(elsewhere, path) {
        Some((_, real, "")) => real.to_owned(),
        Some((_, real, rest)) => real.join(rest),
        None => root.join(path),
    }
}

/// Opens a folder that somebody named, and not one that a link in its place leads to by now.
fn open_itself(usual: &str, noted: &Path) -> Result<Dir, String> {
    let shown = noted.display();

    let folder = match Dir::open_ambient_dir(noted, ambient_authority()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{shown}, which is {usual} for you, cannot be used: {error}"));
        }

        folder => folder.ok(),
    };

    // A link could come and go in between, so what the path says counts before and after.
    let is_right = |folder: &Dir| is_itself(noted) && is_at(folder, noted) && is_itself(noted);

    folder
        .filter(is_right)
        .ok_or_else(|| format!("{shown}, which is {usual} for you, is gone, or a link now"))
}

/// Whether a folder is there, with no link on the way.
pub(crate) fn is_itself(folder: &Path) -> bool {
    folder.is_dir() && real(folder).is_ok_and(|real| real == folder)
}

/// Whether an open folder is the one at a path. A link could have been there for a moment.
#[cfg(unix)]
fn is_at(folder: &Dir, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    use cap_std::fs::MetadataExt as _;

    match (folder.dir_metadata(), path.symlink_metadata()) {
        (Ok(open), Ok(there)) => (open.dev(), open.ino()) == (there.dev(), there.ino()),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_at(_: &Dir, _: &Path) -> bool {
    true
}

/// Where a folder would be if nobody had named it, which can be in another one that somebody did name.
pub fn usual_path(root: &Path, elsewhere: &Folders, folder: &str) -> PathBuf {
    let mut others = elsewhere.clone();

    others.remove(folder);

    real_path(root, &others, folder)
}

/// Why no agent would look where a path in a folder that is somewhere else goes.
pub(crate) fn check(root: &Path, elsewhere: &Folders, path: &str) -> Result<(), String> {
    for (usual, noted) in elsewhere.iter().filter(|(usual, _)| below(usual, path).is_some()) {
        let at = usual_path(root, elsewhere, usual);
        let is_link = at.symlink_metadata().is_ok_and(|found| found.is_symlink());

        if is_link && real(&at).ok().as_deref() != Some(Path::new(noted)) {
            return Err(format!(
                "{usual} is a link that does not lead to {noted}, as you said to Keela. Put the link back. If you did not \
                 change it, look who did"
            ));
        }
    }

    Ok(())
}

/// Finds two paths that are really one file, which can only be with a folder that is somewhere else.
#[derive(Default)]
pub(crate) struct Seen(BTreeMap<PathBuf, String>);

impl Seen {
    /// Notes a path of a folder `root` without links on the way. Gives the other path when there is one.
    pub fn note(&mut self, root: &Path, elsewhere: &Folders, path: &str) -> Option<String> {
        if elsewhere.is_empty() {
            return None;
        }

        let mut place = real_path(root, elsewhere, path);

        // The disk takes both for one name there.
        if cfg!(any(windows, target_os = "macos")) {
            place = place.to_string_lossy().to_lowercase().into();
        }

        self.0.insert(place, path.to_owned()).filter(|other| other != path)
    }
}

/// Whether a path is a folder that is somewhere else, or in one, or above one.
pub(crate) fn touches(usual: &str, path: &str) -> bool {
    below(usual, path).is_some() || below(path, usual).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_folder_has_a_path_and_a_similar_name_does_not() {
        let elsewhere = Folders::from([
            (".desk".to_owned(), "/dots/desk".to_owned()),
            (".desk/skills".to_owned(), "/dots/skills".to_owned()),
        ]);

        for (path, real) in [
            (".desk", "/dots/desk"),
            (".desk/a.md", "/dots/desk/a.md"),
            (".desk/skills", "/dots/skills"),
            (".desk/skills/a/b", "/dots/skills/a/b"),
            (".desk/skills.md", "/dots/desk/skills.md"),
            (".desk.json", "/home/ada/.desk.json"),
            ("other/.desk/a", "/home/ada/other/.desk/a"),
        ] {
            assert_eq!(real_path(Path::new("/home/ada"), &elsewhere, path), Path::new(real));
        }
    }
}
