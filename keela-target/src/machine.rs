//! What is not the same on every computer: where the folder of an agent is, and whether its program is there.
//!
//! A plugin sees neither. Keela looks at it for a plan, and only tells a person.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::commands::{is_program, looks_secret};
use crate::describe::Description;
use crate::install::is_open_address;
use crate::names::{is_in, is_inside};
use crate::protocol::Scope;
use crate::variables::mistakes_in_variables;

/// A variable of the environment that has an agent look for one of its folders somewhere else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovedBy {
    pub variable: String,
    /// The folder by its usual path in the home, such as `.paper`.
    pub folder: String,

    /// Where it is below the folder that the variable has. Without it, the variable has the folder itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub below: String,

    /// The files beside the folder that the agent looks for in the one of the variable, too. Nobody can say in Keela where
    /// they are, because it only knows folders that are somewhere else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// How a person gets a program that Keela cannot install, because nobody says a checksum for it.
///
/// The plugin only names the addresses, so that the command around them is always one of Keela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByHand {
    pub program: String,
    /// The page that explains it.
    pub page: String,
    /// The official script for Linux and macOS.
    pub unix: String,
    /// The one for PowerShell.
    pub windows: String,
}

impl ByHand {
    /// The command as people copy it. It runs what comes from the network, so they have to see the address.
    pub fn command(&self, is_windows: bool) -> String {
        if is_windows {
            format!("irm {} | iex", self.windows)
        } else {
            format!("curl -fsSL {} | bash", self.unix)
        }
    }
}

impl Description {
    pub(crate) fn mistakes_in_machine(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();

        let variables: Vec<_> = self.moved_by.iter().map(|one| one.variable.clone()).collect();

        found.extend(mistakes_in_variables(&variables));

        for MovedBy { folder, below, files, .. } in &self.moved_by {
            let is_path =
                |path: &str| is_inside(path) && !path.contains('*') && !looks_secret(path);

            let is_file = |path: &String| {
                self.places.iter().any(|place| place.scope == Scope::Home && place.path == *path)
            };

            let is_right = is_path(folder)
                && self.is_around(folder)
                && (below.is_empty() || is_path(below))
                && (files.is_empty() || below.is_empty())
                && files.iter().all(|file| is_path(file) && !file.contains('/') && is_file(file))
                && files.iter().chain([folder]).all(|path| seen.insert(path));

            if !is_right {
                found.push(
                    "a variable that moves a folder needs one with a place of the home in it, each once, a path \
                     below it, and files that are places of the home, too"
                        .to_owned(),
                );
            }
        }

        let Some(ByHand { program, page, unix, windows }) = &self.by_hand else {
            return found;
        };

        if self.install.is_some() {
            found.push("Keela installs its program, so nobody has to do that by hand".to_owned());
        }

        if !is_program(program) || ![page, unix, windows].into_iter().all(|at| is_open_address(at))
        {
            found.push(
                "a program that a person installs needs a plain name, and three addresses that begin with `https://`, \
                 with at most 300 characters, and in each part of the path only letters, digits, and `-_.+`"
                    .to_owned(),
            );
        }

        found
    }

    /// Whether a folder has something in it that a setup writes to the home.
    fn is_around(&self, folder: &str) -> bool {
        self.places.iter().any(|place| place.scope == Scope::Home && is_in(&place.path, folder))
    }
}
