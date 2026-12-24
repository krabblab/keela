//! What a program could change so that something runs which nobody named, such as a hook in the settings of its agent.
//!
//! Only its permissions count, and not what it does: another program can have written there before, for this one.

use std::fs;
use std::path::{Component, Path, PathBuf};

use keela_target::{Description, Grant, Location, Scope};

use crate::agents::{Agents, Here};
use crate::folders::home;
use crate::permissions::{Permissions, real, steps, whole};
use crate::targets::Targets;

/// How many files of a folder are looked at for links. No settings have as many.
const MOST_FILES: usize = 10_000;

/// How deep somebody looks for links in the settings of an agent.
const DEPTH: usize = 2;

/// Somebody who can make anything run, without a permission for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exposed {
    /// The agents whose `write` it is. Without any, it is that of the program itself.
    pub agents: Vec<String>,
    pub what: Vec<Exposure>,
}

/// Something whose change makes something run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exposure {
    /// The files of a target, by its title.
    Settings(String),
    /// The plugins that Keela starts.
    Plugins,
    /// A folder of `PATH`, where an agent finds the programs that it starts.
    Programs(PathBuf),
}

/// A place that matters, with every path that leads there.
struct Spot {
    ways: Vec<Key>,
    counts: Counts,
    of: Exposure,
}

/// What counts in a folder.
enum Counts {
    All,
    /// The files with such names, in small letters.
    Named(Location),
    /// What stands right in it, because nobody looks for programs any deeper.
    Direct,
}

/// The parts of a path in a form in which one place has one name. Letters in another case are the same on macOS and
/// Windows, and where they are not, a warning too many does no harm.
type Key = Vec<String>;

pub(crate) fn key(path: &Path) -> Key {
    let name = |part: Component<'_>| {
        let name = part.as_os_str().to_string_lossy().to_lowercase();

        if !cfg!(windows) || !matches!(part, Component::Normal(_)) {
            return name;
        }

        // Windows drops the end of such a name, and takes what follows a colon for a part of the same file.
        name.split(':').next().unwrap_or_default().trim_end_matches(['.', ' ']).to_owned()
    };

    path.components().map(name).collect()
}

impl Spot {
    fn is_in(&self, written: &Key) -> bool {
        self.ways.iter().any(|way| {
            if way.starts_with(written) {
                return true;
            }

            let Some(inside) = written.strip_prefix(way.as_slice()) else {
                return false;
            };

            match &self.counts {
                Counts::All => true,
                Counts::Direct => inside.len() == 1,

                Counts::Named(names) => names.pattern().is_some_and(|pattern| {
                    names.holds(&format!("{}/{}", pattern.folder, inside[0]))
                }),
            }
        })
    }
}

impl Agents {
    /// Who can make anything run around the agent of a target, for a person who has to agree. The most dangerous
    /// reason comes first.
    pub fn exposed(
        &self,
        target: &str,
        permissions: &Permissions,
        grants: &[&Grant],
        folder: &Path,
    ) -> Vec<Exposed> {
        let Some(Ok(Here { installed, .. })) = self.of(target) else {
            return Vec::new();
        };

        let own = permissions.write.iter().map(|path| whole(folder, path)).collect();

        let of_agents = grants
            .iter()
            .filter(|grant| grant.target == target)
            .map(|grant| (vec![grant.agent.clone()], changed_by(grant, folder)));

        let writers: Vec<(_, Vec<PathBuf>)> = std::iter::once((Vec::new(), own))
            .chain(of_agents)
            .filter(|(_, written)| !written.is_empty())
            .collect();

        // Looking for all the places takes a moment.
        if writers.is_empty() {
            return Vec::new();
        }

        let spots = spots(&installed.description, folder);

        let mut exposed: Vec<Exposed> = Vec::new();

        for (agents, written) in writers {
            let keys: Vec<_> = written
                .iter()
                .flat_map(|path| [Some(key(path)), real(path).ok().map(|real| key(&real))])
                .flatten()
                .collect();

            let mut what: Vec<Exposure> = Vec::new();

            for spot in &spots {
                if !what.contains(&spot.of) && keys.iter().any(|written| spot.is_in(written)) {
                    what.push(spot.of.clone());
                }
            }

            let is_same = |other: &&mut Exposed| {
                !agents.is_empty() && !other.agents.is_empty() && other.what == what
            };

            if let Some(other) = exposed.iter_mut().find(is_same) {
                let new = agents.into_iter().filter(|agent| !other.agents.contains(agent));

                other.agents.extend(new.collect::<Vec<_>>());
            } else if !what.is_empty() {
                exposed.push(Exposed { agents, what });
            }
        }

        exposed
    }
}

/// What an agent may write. Its paths can begin in the home of a person, and stand for many files.
fn changed_by(grant: &Grant, folder: &Path) -> Vec<PathBuf> {
    let place = |path: &str| {
        let fixed: Vec<_> =
            path.split(['/', '\\']).take_while(|part| !part.contains('*')).collect();

        // The root alone has nothing before its first slash.
        let fixed = if fixed == [""] { "/".to_owned() } else { fixed.join("/") };

        match (fixed.strip_prefix('~'), home()) {
            (Some(rest), Some(home)) => whole(&home, rest.trim_start_matches('/')),
            _ => whole(folder, &fixed),
        }
    };

    grant.changes().map(place).collect()
}

fn spots(description: &Description, folder: &Path) -> Vec<Spot> {
    let settings = description.places.iter().flat_map(|place| {
        // An agent can also take the settings of a project around the folder in which it works.
        let bases: Vec<_> = match place.scope {
            Scope::Project => folder.ancestors().map(Path::to_owned).collect(),
            Scope::Home => home().into_iter().collect(),
        };

        bases.into_iter().map(|base| settings(&base, place, &description.title))
    });

    let plugins = Targets::open().ok().map(|targets| Spot {
        ways: keys(targets.folder()),
        counts: Counts::All,
        of: Exposure::Plugins,
    });

    let folders = std::env::var_os("PATH").unwrap_or_default();

    let programs = std::env::split_paths(&folders).filter(|folder| folder.is_absolute());

    settings.chain(plugins).chain(programs.flat_map(|folder| programs_in(&folder))).collect()
}

fn settings(base: &Path, place: &Location, title: &str) -> Spot {
    let path = place.pattern().map_or(place.path.trim_end_matches('/'), |pattern| pattern.folder);
    let path = base.join(path);

    let mut ways = keys(&path);

    ways.extend(links(&path, DEPTH).iter().flat_map(|link| keys(link)));

    let counts = match place.pattern() {
        Some(_) => Counts::Named(Location { path: place.path.to_lowercase(), ..place.clone() }),
        None => Counts::All,
    };

    Spot { ways, counts, of: Exposure::Settings(title.to_owned()) }
}

/// A folder of `PATH`, and what the links in it lead to.
fn programs_in(folder: &Path) -> [Spot; 2] {
    let of = Exposure::Programs(folder.to_owned());
    let led_to = links(folder, 1).iter().flat_map(|link| keys(link)).collect();

    [
        Spot { ways: keys(folder), counts: Counts::Direct, of: of.clone() },
        Spot { ways: led_to, counts: Counts::All, of },
    ]
}

/// Every path on the way to where a path leads.
fn keys(path: &Path) -> Vec<Key> {
    let mut keys: Vec<_> = steps(path).iter().map(|step| key(step)).collect();

    keys.extend(real(path).ok().map(|real| key(&real)));
    keys.dedup();
    keys
}

/// The links in a folder. Only their names are read.
fn links(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let mut links = Vec::new();
    let mut folders = vec![(folder.to_owned(), depth)];
    let mut left = MOST_FILES;

    while let Some((folder, depth)) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Some(less) = left.checked_sub(1) else {
                return links;
            };

            left = less;

            match entry.file_type() {
                Ok(kind) if kind.is_symlink() => links.push(entry.path()),
                Ok(kind) if kind.is_dir() && depth > 1 => folders.push((entry.path(), depth - 1)),

                _ => {}
            }
        }
    }

    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_counts_as_the_target_says() {
        let place = Location { scope: Scope::Project, path: ".Desk/*.desk.toml".to_owned() };
        let spot = settings(Path::new("/none"), &place, "Desk");

        for (path, is_in) in [
            ("/none", true),
            ("/none/.desk", true),
            ("/none/.desk/A.desk.toml", true),
            ("/none/.desk/notes.txt", false),
            ("/none/.desks", false),
            ("/other", false),
        ] {
            assert_eq!(spot.is_in(&key(Path::new(path))), is_in, "{path}");
        }
    }
}
