//! What a program could change so that something runs which nobody named, such as a hook in the settings of its agent.
//!
//! Only its permissions count, and not what it does: another program can have written there before, for this one.

use std::fs;
use std::path::{Path, PathBuf};

use keela_target::{Description, Grant, Location, Scope};

use crate::agents::{Agents, Here};
use crate::areas::{Area, Counts, Spot, is_named};
use crate::asking::usual_calls;
use crate::cache::Cache;
use crate::folders::home;
use crate::ownership::Ownership;
use crate::permissions::{Permissions, below, program_folders, real};
use crate::targets::Targets;

/// How many files are looked at for links in the settings of an agent. With more, nobody knows where they lead.
const MOST_FILES: usize = 100_000;

/// Where programs look for folders of a home that a variable can move, and that variable.
const MOVED: [(&str, &str); 4] = [
    (".config/", "XDG_CONFIG_HOME"),
    (".local/share/", "XDG_DATA_HOME"),
    (".local/state/", "XDG_STATE_HOME"),
    (".cache/", "XDG_CACHE_HOME"),
];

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
    /// What Keela remembers of its changes. The next `keela apply` puts back the files of one that was interrupted, such
    /// as settings with a hook, before it asks anything.
    Records,
    /// What somebody said yes to, the programs that Keela made ready, and what the agents of other programs have to know.
    Agreements,
    /// A folder of `PATH`, where an agent finds the programs that it starts.
    Programs(PathBuf),
}

/// The places that matter for one reason.
type Reason = (Vec<Spot>, Exposure);

impl Agents {
    /// Who can make anything run around the agent of a target, for a person who has to agree. The most dangerous
    /// reason comes first. Without a target, only Keela itself counts.
    pub fn exposed(
        &self,
        target: Option<&str>,
        permissions: &Permissions,
        grants: &[&Grant],
        folder: &Path,
    ) -> Vec<Exposed> {
        // Without its agent, a program can still change the files of Keela.
        let here = target.and_then(|target| self.of(target)?.as_ref().ok());

        let own: Vec<_> = permissions.write.iter().map(|path| Area::of(folder, path)).collect();

        let of_agents = grants
            .iter()
            .filter(|grant| target == Some(&*grant.target))
            .map(|grant| (vec![grant.agent.clone()], changed_by(grant, folder).collect()));

        let writers: Vec<(_, Vec<Area>)> = std::iter::once((Vec::new(), own))
            .chain(of_agents)
            .filter(|(_, written)| !written.is_empty())
            .collect();

        // Looking for all the places takes a moment.
        if writers.is_empty() {
            return Vec::new();
        }

        let mut reasons: Vec<_> =
            here.map(|here| settings(&here.installed.description, folder)).into_iter().collect();

        reasons.extend(of_keela());
        reasons.extend(here.into_iter().flat_map(programs));

        let mut exposed: Vec<Exposed> = Vec::new();

        for (agents, written) in writers {
            let what: Vec<_> = reasons
                .iter()
                .filter(|(spots, _)| {
                    spots.iter().any(|spot| written.iter().any(|area| spot.is_reached(area)))
                })
                .map(|(_, of)| of.clone())
                .collect();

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

/// What an agent may write.
pub(crate) fn changed_by(grant: &Grant, folder: &Path) -> impl Iterator<Item = Area> {
    grant.changes().map(|path| Area::of_pattern(folder, path))
}

/// Everything of a target that its agent goes by, also what a setup never changes, such as another file with hooks.
fn settings(description: &Description, folder: &Path) -> Reason {
    let hiding = description
        .hiding
        .iter()
        .map(|hiding| Location { scope: hiding.scope, path: hiding.path.clone() });

    let mut places: Vec<_> =
        description.places.iter().chain(&description.reads).cloned().chain(hiding).collect();

    places.sort_by(|one, other| one.path.cmp(&other.path));
    places.dedup();

    let mut spots = Vec::new();

    for place in &places {
        match place.scope {
            // An agent can also take the settings of a project around the folder in which it works.
            Scope::Project => {
                for base in folder.ancestors() {
                    spots.extend(files(&below(base, fixed(place)), place));
                }
            }

            Scope::Home => {
                spots.extend(
                    home().iter().flat_map(|home| files(&below(home, fixed(place)), place)),
                );

                let moved = MOVED.iter().filter_map(|(usual, name)| {
                    let inside = fixed(place).strip_prefix(usual)?;
                    let folder = std::env::var_os(name).map(PathBuf::from)?;

                    folder.is_absolute().then(|| below(&folder, inside))
                });

                spots.extend(moved.flat_map(|path| files(&path, place)));
            }
        }
    }

    // A variable can move all of it, as `DESK_HOME` would.
    let variables = description.asks.iter().flat_map(|asks| &asks.variables);

    for value in variables.filter_map(std::env::var_os).filter(|value| !value.is_empty()) {
        let path = folder.join(&value);

        if Path::new(&value).is_absolute() || path.is_dir() {
            spots.extend(files(&path, &Location { scope: Scope::Home, path: String::new() }));
        }
    }

    (spots, Exposure::Settings(description.title.clone()))
}

/// A place without the names of files that it is only for.
fn fixed(place: &Location) -> &str {
    place.pattern().map_or(place.path.trim_end_matches('/'), |pattern| pattern.folder)
}

/// A file or a folder of settings, and everything that a link in it leads to.
fn files(path: &Path, place: &Location) -> Vec<Spot> {
    let is_pattern = place.pattern().is_some();
    let counts = if is_pattern { Counts::Named(place.clone()) } else { Counts::All };

    let mut spots = vec![Spot::new(path, counts)];

    let links = if is_pattern {
        // The folder can have much more that is for something else.
        links(path, false, |name| is_named(place, name))
    } else {
        links(path, true, |_| true)
    };

    match links {
        Some(links) => spots.extend(links.iter().map(|link| Spot::known(link, Counts::All))),
        None => spots.push(Spot::unknown()),
    }

    spots
}

/// What Keela itself goes by.
fn of_keela() -> impl Iterator<Item = Reason> {
    let plugins =
        Targets::open().ok().map(|targets| (targets.folder().to_owned(), Exposure::Plugins));

    // Fetched setups are not here, because each use compares them with their checksum in the project.
    let others = [
        (Ownership::usual(), Exposure::Records),
        (Cache::usual(), Exposure::Agreements),
        (usual_calls(), Exposure::Agreements),
    ];

    let others = others.into_iter().filter_map(|(folder, of)| Some((folder?, of)));

    let mut reasons: Vec<Reason> = Vec::new();

    for (folder, of) in plugins.into_iter().chain(others) {
        let spot = Spot::new(&folder, Counts::All);

        match reasons.iter_mut().find(|(_, other)| *other == of) {
            Some((spots, _)) => spots.push(spot),
            None => reasons.push((vec![spot], of)),
        }
    }

    reasons.into_iter()
}

/// The folders in which an agent finds programs, its own included, and what stands in them.
fn programs(here: &Here) -> Vec<Reason> {
    let own = here.program.parent();

    let mut reasons: Vec<Reason> = Vec::new();

    for folder in program_folders() {
        let of = Exposure::Programs(folder.clone());

        if reasons.iter().any(|(_, other)| *other == of) {
            continue;
        }

        let mut spots = vec![Spot::known(&folder, Counts::Direct)];

        match links(&folder, false, |_| true) {
            Some(links) => spots.extend(links.iter().map(|link| Spot::known(link, Counts::All))),
            None => spots.push(Spot::unknown()),
        }

        if own == Some(&folder) {
            spots.extend(beside(&here.program));
        }

        reasons.push((spots, of));
    }

    reasons
}

/// What lies beside the program of an agent when that, or its folder, is a link to somewhere else, because such a program
/// is often only the start of others there.
fn beside(program: &Path) -> Option<Spot> {
    let real = real(program).ok()?;
    let folder = real.parent()?;

    if !program.is_symlink() && !program.parent()?.is_symlink() {
        return None;
    }

    // Its other files are often in a folder beside `bin`.
    let is_bin = folder.file_name().is_some_and(|name| name == "bin");
    let whole = folder.parent().filter(|whole| is_bin && whole.file_name().is_some());

    let is_shared = program_folders().iter().any(|other| other == folder);

    Some(if is_shared {
        Spot::known(folder, Counts::Direct)
    } else {
        Spot::known(whole.unwrap_or(folder), Counts::All)
    })
}

/// The links in a folder whose names count, also those in the folders that they lead to. Only names are read. There is no
/// answer when that would take too long.
fn links(path: &Path, is_deep: bool, counts: impl Fn(&str) -> bool) -> Option<Vec<PathBuf>> {
    let mut links = Vec::new();
    let mut seen = Vec::new();
    let mut folders = vec![path.to_owned()];
    let mut left = MOST_FILES;

    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            left = left.checked_sub(1)?;

            if !counts(&entry.file_name().to_string_lossy()) {
                continue;
            }

            let path = entry.path();

            let is_folder = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => {
                    links.push(path.clone());

                    // One that leads around would never end.
                    let end = real(&path).ok().filter(|end| end.is_dir() && !seen.contains(end));

                    seen.extend(end.clone());
                    end.is_some()
                }

                Ok(kind) => kind.is_dir(),
                Err(_) => false,
            };

            if is_deep && is_folder {
                folders.push(path);
            }
        }
    }

    Some(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They are somewhere else on each system, and always where Keela itself looks for them.
    #[test]
    fn the_folders_of_keela_matter_wherever_they_are() {
        let data = crate::folders::data().unwrap();
        let caches = crate::folders::caches().unwrap();
        let reasons: Vec<_> = of_keela().collect();

        for (folder, of) in [
            (data.join("targets"), Exposure::Plugins),
            (data.join("state"), Exposure::Records),
            (caches.join("programs"), Exposure::Agreements),
            (caches.join("calls"), Exposure::Agreements),
        ] {
            let (spots, _) = reasons.iter().find(|(_, other)| *other == of).unwrap();

            for (path, wanted) in [
                (folder.join("new"), true),
                (folder.clone(), true),
                (folder.parent().unwrap().to_owned(), true),
                (folder.with_file_name("others"), false),
            ] {
                let area = Area::of(Path::new("/"), path.to_str().unwrap());

                let is_reached = spots.iter().any(|spot| spot.is_reached(&area));

                assert_eq!(is_reached, wanted, "{}", path.display());
            }
        }
    }

    /// Its folder can be the link, and the program in it a plain file.
    #[cfg(unix)]
    #[test]
    fn what_a_linked_folder_of_programs_needs_counts() {
        use std::os::unix::fs::symlink;

        let folder = crate::folders::Temporary::new("beside").unwrap();
        let folder = folder.path().canonicalize().unwrap();

        for inside in ["opt/bin", "opt/lib", "plain/bin"] {
            fs::create_dir_all(folder.join(inside)).unwrap();
        }

        fs::write(folder.join("opt/bin/desk"), "").unwrap();
        fs::write(folder.join("plain/bin/desk"), "").unwrap();
        symlink("opt/bin", folder.join("link")).unwrap();

        let spot = beside(&folder.join("link/desk")).unwrap();

        for (path, wanted) in [("opt/lib/new", true), ("opt/bin/new", true), ("other", false)] {
            assert_eq!(spot.is_reached(&Area::of(&folder, path)), wanted, "{path}");
        }

        assert!(beside(&folder.join("plain/bin/desk")).is_none());
    }

    /// Settings can be links to folders of links.
    #[cfg(unix)]
    #[test]
    fn links_are_followed_to_their_end() {
        use std::os::unix::fs::symlink;

        let folder = crate::folders::Temporary::new("links").unwrap();
        let folder = folder.path();

        for inside in ["desk/a/b/c", "more/deep", "end"] {
            fs::create_dir_all(folder.join(inside)).unwrap();
        }

        symlink("../../../../more", folder.join("desk/a/b/c/link")).unwrap();
        symlink("../../end", folder.join("more/deep/link")).unwrap();
        symlink("..", folder.join("more/deep/around")).unwrap();

        let place = Location { scope: Scope::Home, path: "desk/".to_owned() };
        let spots = files(&folder.join("desk"), &place);

        for (path, wanted) in [("end", true), ("more/new", true), ("desk", true), ("other", false)]
        {
            let area = Area::of(folder, path);

            assert_eq!(spots.iter().any(|spot| spot.is_reached(&area)), wanted, "{path}");
        }
    }
}
