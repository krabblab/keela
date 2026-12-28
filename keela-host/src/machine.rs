//! Whether an agent looks where Keela writes, and whether it is there at all.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use keela_target::{ByHand, Description, MovedBy, Output, is_in};

use crate::elsewhere::{Folders, real_path};
use crate::permissions::{real, search};

/// A folder of an agent that a variable of the environment has somewhere else than where Keela writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strayed {
    pub target: String,
    pub title: String,
    pub variable: String,
    /// The usual path in the home, of the folder or of a file beside it.
    pub folder: String,
    pub is_file: bool,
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

/// The folders with outputs of a target that its agent would look for somewhere else, and the files beside them. A folder
/// that its person named is as they want it.
pub fn strayed(
    home: &Path,
    elsewhere: &Folders,
    description: &Description,
    outputs: &[Output],
    value_of: impl Fn(&str) -> Option<OsString>,
) -> Vec<Strayed> {
    let is_written = |moved: &MovedBy, folder: &str, is_file: bool| {
        if is_file {
            return outputs.iter().any(|output| output.path() == folder);
        }

        !elsewhere.contains_key(&moved.folder)
            && outputs.iter().any(|output| is_in(output.path(), folder))
    };

    let look = |moved: &MovedBy, folder: &String, is_file: bool| {
        if !is_written(moved, folder, is_file) {
            return None;
        }

        let MovedBy { variable, below, .. } = moved;
        let value = PathBuf::from(value_of(variable).filter(|value| !value.is_empty())?);

        let there = match (is_file, below.is_empty()) {
            (true, _) => value.join(folder),
            (false, true) => value,
            (false, false) => value.join(below),
        };

        let usual = real_path(home, elsewhere, folder);

        let found = real(&there).ok().filter(|there| is_file || there.is_dir());

        if there == usual || found.is_some() && found == real(&usual).ok() {
            return None;
        }

        Some(Strayed {
            target: description.name.clone(),
            title: description.title.clone(),
            variable: variable.clone(),
            folder: folder.clone(),
            is_file,
            real: found.filter(|_| there.is_absolute() && !is_file),
        })
    };

    let all = description.moved_by.iter().flat_map(|moved| {
        let files = moved.files.iter().map(|file| (file, true));

        std::iter::once((&moved.folder, false))
            .chain(files)
            .filter_map(|(path, is_file)| look(moved, path, is_file))
    });

    all.collect()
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

        // A file beside it goes along, and naming the folder does not help it.

        let mut moved = description("");

        moved.moved_by[0].files = vec![".desk.json".to_owned()];

        let outputs: Vec<Output> = serde_json::from_value(serde_json::json!([
            { "file": { "path": ".desk.json", "text": "{}" } }
        ]))
        .unwrap();

        for (value, is_told) in [(folder.join("other"), true), (home.clone(), false)] {
            let value_of = |_: &str| Some(value.clone().into_os_string());

            let found = strayed(&home, &named, &moved, &outputs, value_of);
            let found: Vec<_> = found.iter().map(|one| (&*one.folder, one.is_file)).collect();

            let expected = is_told.then_some((".desk.json", true));

            assert_eq!(found, Vec::from_iter(expected));
        }

        fs::remove_dir_all(&folder).unwrap();
    }
}
