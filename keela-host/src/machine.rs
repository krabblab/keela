//! Whether an agent looks where Keela writes, and whether it is there at all.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use keela_target::{ByHand, Description, MovedBy, Output};

use crate::elsewhere::{Folders, real_path};
use crate::permissions::{real, search};

/// A folder of an agent that a variable of the environment has somewhere else than where Keela writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strayed {
    pub target: String,
    pub title: String,
    pub variable: String,
    /// The usual path in the home.
    pub folder: String,
    /// Where the agent looks. Without a folder there, the variable could hold anything, and nothing of it is shown.
    pub real: Option<PathBuf>,
}

/// A program that is not there, and that a person has to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Absent {
    pub target: String,
    pub title: String,
    pub program: String,
    pub command: String,
    pub page: String,
}

/// The folders with outputs of a target that its agent would look for somewhere else. One that its person named is as they
/// want it.
pub fn strayed(
    home: &Path,
    elsewhere: &Folders,
    description: &Description,
    outputs: &[Output],
    value_of: impl Fn(&str) -> Option<OsString>,
) -> Vec<Strayed> {
    let look = |moved: &MovedBy| {
        let MovedBy { variable, folder, below } = moved;

        let is_in =
            |path: &str| path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));

        if elsewhere.contains_key(folder) || !outputs.iter().any(|output| is_in(output.path())) {
            return None;
        }

        let value = PathBuf::from(value_of(variable).filter(|value| !value.is_empty())?);
        let there = if below.is_empty() { value } else { value.join(below) };

        let usual = real_path(home, elsewhere, folder);

        let found = real(&there).ok().filter(|there| there.is_dir());

        if there == usual || found.is_some() && found == real(&usual).ok() {
            return None;
        }

        Some(Strayed {
            target: description.name.clone(),
            title: description.title.clone(),
            variable: variable.clone(),
            folder: folder.clone(),
            real: found.filter(|_| there.is_absolute()),
        })
    };

    description.moved_by.iter().filter_map(look).collect()
}

/// The program of a target that only a person can install, when nobody has done that yet.
pub fn absent(description: &Description) -> Option<Absent> {
    let by_hand = description.by_hand.as_ref()?;
    let ByHand { program, page, .. } = by_hand;

    search(program).is_err().then(|| Absent {
        target: description.name.clone(),
        title: description.title.clone(),
        program: program.clone(),
        command: by_hand.command(cfg!(windows)),
        page: page.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    /// Only what is a folder is shown, because nobody knows what somebody has in a variable.
    #[test]
    fn a_folder_that_a_variable_moves_is_told_until_somebody_names_it() {
        let folder = std::env::temp_dir().join(format!("keela-strayed-{}", std::process::id()));

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("home/.desk")).unwrap();
        fs::create_dir_all(folder.join("other/desk")).unwrap();

        let folder = real(&folder).unwrap();
        let home = folder.join("home");

        let description = |below: &str| -> Description {
            serde_json::from_value(serde_json::json!({
                "name": "desk", "title": "Desk", "version": "1", "features": [], "places": [],
                "moved_by": [{ "variable": "DESK_HOME", "folder": ".desk", "below": below }],
            }))
            .unwrap()
        };

        let outputs: Vec<Output> = serde_json::from_value(serde_json::json!([
            { "file": { "path": ".desk/a.md", "text": "a" } }
        ]))
        .unwrap();

        let look =
            |value: Option<PathBuf>, below: &str, elsewhere: &Folders, outputs: &[Output]| {
                let value_of = |name: &str| {
                    assert_eq!(name, "DESK_HOME");
                    value.clone().map(PathBuf::into_os_string)
                };

                let found = strayed(&home, elsewhere, &description(below), outputs, value_of);

                found.into_iter().next().map(|one| one.real)
            };

        let none = Folders::new();
        let other = folder.join("other/desk");

        assert_eq!(look(Some(other.clone()), "", &none, &outputs), Some(Some(other.clone())));

        assert_eq!(
            look(Some(folder.join("other")), "desk", &none, &outputs),
            Some(Some(other.clone()))
        );

        assert_eq!(look(Some("s3cret".into()), "", &none, &outputs), Some(None));

        for value in
            [None, Some(PathBuf::new()), Some(home.join(".desk")), Some(home.join(".desk/"))]
        {
            assert_eq!(look(value, "", &none, &outputs), None);
        }

        // Whoever named a folder knows better, and one without anything of the setup does not matter.
        let named = Folders::from([(".desk".to_owned(), "/somewhere".to_owned())]);

        assert_eq!(look(Some(other.clone()), "", &named, &outputs), None);
        assert_eq!(look(Some(other), "", &none, &[]), None);

        fs::remove_dir_all(&folder).unwrap();
    }
}
