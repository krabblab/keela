//! Folders of agents that are really somewhere else, as in a repository with the settings of a person.
//!
//! Keela follows no link where it writes, because a link can change or come from somebody else. So a person
//! says once where a folder really is, and everything goes there by that name.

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
    /// The longest path comes first, because one can be inside of another one.
    elsewhere: Vec<(String, Dir)>,
    /// The folder of a person, who can say that one of its folders is somewhere else.
    home: Option<PathBuf>,
}

impl Root {
    pub fn open(root: &Path, elsewhere: &Folders) -> io::Result<Self> {
        let open = |path: &Path| Dir::open_ambient_dir(path, ambient_authority());

        let opened = elsewhere.iter().map(|(usual, real)| {
            let folder = open(Path::new(real)).map_err(|error| {
                io::Error::new(error.kind(), format!("{real}, which is {usual} for you: {error}"))
            })?;

            Ok((usual.clone(), folder))
        });

        let mut elsewhere = opened.collect::<io::Result<Vec<_>>>()?;

        elsewhere.sort_by_key(|(usual, _)| std::cmp::Reverse(usual.len()));

        Ok(Self { folder: open(root)?, elsewhere, home: None })
    }

    pub fn of_home(self, home: Option<PathBuf>) -> Self {
        Self { home, ..self }
    }

    /// What somebody can do about a link in the way.
    pub fn way_around(&self, path: &str) -> String {
        let meant = self.home.as_ref().and_then(|home| {
            let real = real(&home.join(path)).ok().filter(|real| real.is_dir())?;
            let real = real.to_str()?;

            Some(format!(
                ". Put the real folder there, or, when {real} is the right one, say so with \
                 `keela folder add {} {}`",
                shells::word(path),
                shells::word(real)
            ))
        });

        meant.unwrap_or_else(|| ". Put the real thing there".to_owned())
    }

    /// The open folder that has a path, and the path in there.
    fn at<'p>(&self, path: &'p str) -> (&Dir, &'p str) {
        let found =
            self.elsewhere.iter().find_map(|(usual, folder)| Some((folder, below(usual, path)?)));

        match found {
            Some((folder, "")) => (folder, "."),
            Some(found) => found,
            None => (&self.folder, path),
        }
    }

    pub fn symlink_metadata(&self, path: &str) -> io::Result<Metadata> {
        let (folder, path) = self.at(path);

        folder.symlink_metadata(path)
    }

    pub fn metadata(&self, path: &str) -> io::Result<Metadata> {
        let (folder, path) = self.at(path);

        folder.metadata(path)
    }

    pub fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }

    pub fn is_dir(&self, path: &str) -> bool {
        self.metadata(path).is_ok_and(|found| found.is_dir())
    }

    pub fn read_dir(&self, path: &str) -> io::Result<ReadDir> {
        let (folder, path) = self.at(path);

        folder.read_dir(path)
    }

    pub fn open_file(&self, path: &str) -> io::Result<File> {
        let (folder, path) = self.at(path);

        folder.open(path)
    }

    pub fn open_with(&self, path: &str, options: &OpenOptions) -> io::Result<File> {
        let (folder, path) = self.at(path);

        folder.open_with(path, options)
    }

    pub fn create_dir(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path);

        folder.create_dir(path)
    }

    pub fn remove_dir(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path);

        folder.remove_dir(path)
    }

    pub fn remove_file(&self, path: &str) -> io::Result<()> {
        let (folder, path) = self.at(path);

        folder.remove_file(path)
    }

    /// Gives a file another name in the folder where it is.
    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let (folder, from) = self.at(from);
        let (other, to) = self.at(to);

        folder.rename(from, other, to)
    }

    #[cfg(unix)]
    pub fn set_permissions(&self, path: &str, to: cap_std::fs::Permissions) -> io::Result<()> {
        let (folder, path) = self.at(path);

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

/// Why nothing can go to a path in a folder that is somewhere else. `seen` has each real place so far with its path.
pub(crate) fn check(
    root: &Path,
    elsewhere: &Folders,
    path: &str,
    seen: &mut BTreeMap<PathBuf, String>,
) -> Result<(), String> {
    if elsewhere.is_empty() {
        return Ok(());
    }

    // The agent would read what is behind the link, and Keela would write into another folder.
    if let Some((usual, noted, _)) = nearest(elsewhere, path) {
        let at = root.join(usual);
        let is_link = at.symlink_metadata().is_ok_and(|found| found.is_symlink());

        if is_link && real(&at).ok().as_deref() != Some(noted) {
            return Err(format!(
                "{usual} is a link that does not lead to {}, as you said to Keela. `keela folder add` takes the \
                 right one",
                noted.display()
            ));
        }
    }

    let place = real_path(&real(root).unwrap_or_else(|_| root.to_owned()), elsewhere, path);

    match seen.insert(place, path.to_owned()) {
        Some(other) if other != path => Err(format!(
            "it is the same file as {other}, because one of their folders is somewhere else"
        )),

        _ => Ok(()),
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
