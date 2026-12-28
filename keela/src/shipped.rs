//! The plugins that come with Keela, in a folder beside it. Keela knows none of them by name.

use std::env;
use std::io;
use std::path::{Path, PathBuf};

use keela_host::{Candidate, Installed, real};
use keela_target::is_name;

const FOLDER: &str = "keela-plugins";

/// Each program is called this and the name of its target.
const PREFIX: &str = "keela-plugin-";

/// A plugin that somebody could install.
pub struct Shipped {
    /// The name of its target, as a setup has it.
    pub name: String,
    pub path: PathBuf,
}

/// The path of a file that was installed with Keela. A link to Keela is often in another folder than Keela itself.
pub fn beside(name: &str) -> io::Result<PathBuf> {
    env::current_exe().and_then(|keela| real(&keela)).map(|keela| keela.with_file_name(name))
}

/// All of them, by their names. A Keela that somebody built has none.
pub fn all() -> Vec<Shipped> {
    let files = beside(FOLDER).and_then(|folder| folder.read_dir());

    let mut found: Vec<_> =
        files.into_iter().flatten().flatten().filter_map(|file| shipped(&file.path())).collect();

    found.sort_by(|one, other| one.name.cmp(&other.name));

    found
}

/// A word of the language has no `-`, and the name of a program has no `_`.
fn shipped(path: &Path) -> Option<Shipped> {
    let file = path.file_name()?.to_str()?.strip_suffix(env::consts::EXE_SUFFIX)?;
    let name = file.strip_prefix(PREFIX)?.replace('-', "_");

    (is_name(&name) && path.is_file()).then(|| Shipped { name, path: path.to_owned() })
}

/// The program that somebody means: a file by its path, or a plugin that comes with Keela by the name of its target.
///
/// A plain name is never a file. An error can have it from the setup of a stranger, whose folder can have a program of
/// that name, too.
pub fn program_for(wanted: &Path) -> Result<PathBuf, String> {
    let Some(name) = wanted.to_str().filter(|name| is_name(name)) else {
        return Ok(wanted.to_owned());
    };

    let all = all();
    let word = name.strip_prefix(PREFIX).unwrap_or(name).replace('-', "_");

    if let Some(found) = all.iter().find(|one| one.name == word) {
        return Ok(found.path.clone());
    }

    let what = if all.is_empty() {
        "no plugin comes with this Keela".to_owned()
    } else {
        format!("no plugin for `{name}` comes with Keela. It has {}", names(&all))
    };

    Err(format!("{what}. For a plugin in a file, give its path, such as `./{name}`"))
}

/// The command that installs the plugin of a target.
pub fn command_for(name: &str) -> String {
    let is_here = all().iter().any(|one| one.name == name);

    format!("`keela target add {}`", if is_here { name } else { "PROGRAM" })
}

/// Those that are not installed, and those that Keela now has in another version than the installed one.
pub fn compare(installed: &[Installed]) -> (Vec<String>, Vec<String>) {
    let (mut new, mut other) = (Vec::new(), Vec::new());

    for Shipped { name, path } in all() {
        let Some(old) = installed.iter().find(|one| one.description.name == name) else {
            new.push(name);
            continue;
        };

        // Somebody who took it from elsewhere has a reason, and keeps it.
        let is_other = came_with_keela(&old.from, &path)
            && Candidate::read(&path).is_ok_and(|now| now.sha256 != old.sha256);

        if is_other {
            other.push(name);
        }
    }

    (new, other)
}

/// Whether an installed plugin came from this file, or from the Keela that was somewhere else before.
fn came_with_keela(from: &str, now: &Path) -> bool {
    let from = Path::new(from);
    let is_alike = from.ends_with(Path::new(FOLDER).join(now.file_name().unwrap_or_default()));

    let is_same = || real(from).and_then(|from| Ok(from == real(now)?)).unwrap_or_default();

    is_alike && (!from.exists() || is_same())
}

fn names(all: &[Shipped]) -> String {
    let names: Vec<_> = all.iter().map(|one| format!("`{}`", one.name)).collect();

    names.join(", ")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn only_a_plugin_from_this_keela_or_one_that_is_gone_came_with_it() {
        let folder = env::temp_dir().join(format!("keela-shipped-{}", std::process::id()));
        let [here, elsewhere] = ["here", "elsewhere"].map(|name| folder.join(name).join(FOLDER));

        for place in [&here, &elsewhere] {
            fs::create_dir_all(place).unwrap();
            fs::write(place.join("keela-plugin-desk"), "").unwrap();
        }

        let now = here.join("keela-plugin-desk");

        // Windows writes a path in another way there.
        let noted = |path: &Path| path.canonicalize().unwrap().display().to_string();
        let other = noted(&elsewhere.join("keela-plugin-desk"));

        assert!(came_with_keela(&noted(&now), &now));
        assert!(!came_with_keela(&other, &now));

        fs::remove_dir_all(&elsewhere).unwrap();

        assert!(came_with_keela(&other, &now));
        assert!(!came_with_keela("/gone/keela-plugin-desk", &now));

        fs::remove_dir_all(&folder).unwrap();
    }
}
