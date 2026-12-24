//! Whether a permission reaches a place that matters. Everything that has to know this asks here.
//!
//! One place can have many names, through links, letters in another case, and the forms that a system has for a path. So
//! both sides are compared by all of their names, and by the folders themselves where the system can tell them apart. What
//! cannot be found out counts as reached.

use std::path::{Path, PathBuf};

use keela_target::{Block, Location};

use crate::folders::home;
use crate::paths::{Key, folded, key};
use crate::permissions::{below, real, steps, whole};

/// One way to a path: the parts of its name, after a start that has only one meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Way {
    from: From,
    key: Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// The name is a whole one.
    Root,
    /// It begins in a folder, by the numbers that the system has for that. A system can show one folder in two places.
    #[cfg(unix)]
    Folder(u64, u64),
}

/// What somebody may read or write: a file, or a folder with everything in it. Without any way, nobody knows what it is.
#[derive(Debug)]
pub(crate) struct Area(Option<Vec<Way>>);

/// A place that matters.
#[derive(Debug)]
pub(crate) struct Spot {
    ways: Option<Vec<Way>>,
    counts: Counts,
}

/// What counts in a folder.
#[derive(Debug)]
pub(crate) enum Counts {
    All,
    /// What stands right in it.
    Direct,
    /// What stands right in it and has a name that begins like this.
    Beginning(String),
    /// The files that a target names.
    Named(Location),
}

impl Area {
    /// What a permission of a program covers. It stands for one path, whatever letters are in it.
    pub fn of(folder: &Path, path: &str) -> Self {
        Self::at(&whole(folder, path))
    }

    pub fn at(path: &Path) -> Self {
        Self(ways(path))
    }

    pub fn unknown() -> Self {
        Self(None)
    }

    /// Whether all of it is in another one, by any of its names.
    fn is_in(&self, other: &Self) -> bool {
        let (Some(ways), Some(others)) = (&self.0, &other.0) else {
            return true;
        };

        others.iter().any(|other| {
            ways.iter().any(|way| way.from == other.from && way.key.starts_with(&other.key))
        })
    }

    /// What a permission of an agent covers. Only the agent knows what a pattern means, so this is everything below the
    /// last folder that has a plain name.
    pub fn of_pattern(folder: &Path, text: &str) -> Self {
        let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };

        let mut names = text.split(separators);

        // A variable or the home of somebody else can be anywhere, and `!` takes the meaning around.
        if text.is_empty() || text.starts_with(['$', '%', '!']) {
            return Self(None);
        }

        let plain: Vec<_> = names.by_ref().take_while(|name| !is_pattern(name)).collect();

        // After a name that nobody knows, this can leave the folder.
        if names.any(|name| name == "..") {
            return Self(None);
        }

        let start = match plain.first() {
            Some(&"~") => match home() {
                Some(home) => below(&home, &plain[1..].join("/")),
                None => return Self(None),
            },

            Some(name) if name.starts_with('~') => return Self(None),

            // The root alone has nothing before its first slash.
            Some(&"") if plain.len() == 1 => PathBuf::from("/"),
            _ => whole(folder, &plain.join("/")),
        };

        Self(ways(&start))
    }
}

/// What an agent may read or write although its own `deny` closes it, or `.` when that closes the folder of the work. For
/// some agents the closer of two paths counts, and only here is it known where each of them leads.
///
/// A name alone and a pattern count in more than one folder, so those are for the agent and its plugin.
pub(crate) fn closed_by_itself<'a>(folder: &Path, agent: &'a Block) -> Option<&'a str> {
    let texts = |kind: &str, fields: &'static [&'static str]| {
        let permission = agent.field(kind).and_then(|field| field.value.as_block());

        let found = permission
            .into_iter()
            .flat_map(move |permission| fields.iter().flat_map(|field| permission.words(field)));

        found.collect::<Vec<_>>()
    };

    let closes = |field: &'static [&'static str]| -> Vec<_> {
        let plain = texts("deny", field).into_iter().filter_map(|text| {
            let path = text.strip_suffix("/**").unwrap_or(text);
            let is_name = !path.contains(['/', '\\']) && !matches!(path, "." | "~");

            (!is_name && !path.split('/').any(is_pattern)).then(|| Area::of_pattern(folder, path))
        });

        plain.collect()
    };

    let is_closed = |path: &str, closed: &[Area]| {
        let area = Area::of_pattern(folder, path);

        closed.iter().any(|closed| area.is_in(closed))
    };

    let (unreadable, unwritable) = (closes(&["read"]), closes(&["read", "write"]));

    texts("allow", &["read"])
        .into_iter()
        .chain(["."])
        .find(|path| is_closed(path, &unreadable))
        .or_else(|| {
            texts("allow", &["write"]).into_iter().find(|path| is_closed(path, &unwritable))
        })
}

fn is_pattern(name: &str) -> bool {
    let is_quoted = !cfg!(windows) && name.contains('\\');

    is_quoted || name.contains(['*', '?', '[', '{', '(', '$', '%'])
}

impl Spot {
    pub fn new(path: &Path, counts: Counts) -> Self {
        Self { ways: ways(path), counts }
    }

    /// Something that nobody can use while its place cannot be found, so what is known of it is enough.
    pub fn known(path: &Path, counts: Counts) -> Self {
        let known = || steps(path).iter().filter_map(|step| Way::named(step)).collect();

        Self { ways: Some(ways(path).unwrap_or_else(known)), counts }
    }

    /// A place of which only so much is certain that it is there.
    pub fn unknown() -> Self {
        Self { ways: None, counts: Counts::All }
    }

    pub fn is_reached(&self, area: &Area) -> bool {
        let (Some(ways), Some(others)) = (&self.ways, &area.0) else {
            return true;
        };

        others.iter().any(|other| {
            ways.iter().filter(|way| way.from == other.from).any(|way| {
                // Whoever has a folder around it can put another one in its place.
                way.key.starts_with(&other.key)
                    || other.key.strip_prefix(&*way.key).is_some_and(|inside| self.holds(inside))
            })
        })
    }

    fn holds(&self, inside: &[String]) -> bool {
        match &self.counts {
            Counts::All => true,
            Counts::Direct => inside.len() == 1,
            Counts::Beginning(start) => inside[0].starts_with(&folded(start)),
            Counts::Named(names) => is_named(names, &inside[0]),
        }
    }
}

/// Whether a file in the folder of a pattern has such a name.
pub(crate) fn is_named(names: &Location, name: &str) -> bool {
    let names = Location { path: folded(&names.path), ..names.clone() };

    names
        .pattern()
        .is_none_or(|pattern| names.holds(&format!("{}/{}", pattern.folder, folded(name))))
}

impl Way {
    fn named(path: &Path) -> Option<Self> {
        key(path).map(|key| Self { from: From::Root, key })
    }
}

/// Every way to a path, or nothing when it cannot be found out where that leads.
fn ways(path: &Path) -> Option<Vec<Way>> {
    let steps = steps(path);

    // A link can lead to something that is not there yet.
    let end = real(path).or_else(|_| real(steps.last().map_or(path, PathBuf::as_path))).ok()?;

    // What a link is called on the way does not have to be a place that anybody can compare.
    let mut ways: Vec<_> = steps.iter().filter_map(|step| Way::named(step)).collect();

    ways.push(Way::named(&end)?);

    #[cfg(unix)]
    ways.extend(in_folders(&end));

    ways.dedup();

    Some(ways)
}

/// The ways to a path from each folder around it.
#[cfg(unix)]
fn in_folders(path: &Path) -> impl Iterator<Item = Way> {
    use std::os::unix::fs::MetadataExt;

    path.ancestors().filter_map(|folder| {
        let found = folder.metadata().ok()?;
        let inside = path.strip_prefix(folder).ok()?;

        Some(Way { from: From::Folder(found.dev(), found.ino()), key: key(inside)? })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    use keela_target::Scope;

    /// Written without a system, so that Windows is tested everywhere, too.
    fn meets(area: &[&str], spot: &[&str], counts: Counts) -> bool {
        let way = |parts: &[&str]| Way {
            from: From::Root,
            key: parts.iter().map(|part| (*part).to_owned()).collect(),
        };

        Spot { ways: Some(vec![way(spot)]), counts }.is_reached(&Area(Some(vec![way(area)])))
    }

    #[test]
    fn a_grant_reaches_what_is_around_and_inside() {
        let named =
            || Counts::Named(Location { scope: Scope::Home, path: ".Desk/*.desk.toml".to_owned() });

        for (area, counts, wanted) in [
            (&["d:"][..], Counts::Direct, true),
            (&["d:", "a"], Counts::Direct, true),
            (&["d:", "a", "x"], Counts::Direct, true),
            (&["d:", "a", "x", "y"], Counts::Direct, false),
            (&["d:", "a", "x", "y"], Counts::All, true),
            (&["d:", "ab"], Counts::All, false),
            (&["e:", "a"], Counts::All, false),
            (&["d:", "a", "keela-ask-7"], Counts::Beginning("keela-ASK-".to_owned()), true),
            (&["d:", "a", "keela-asks"], Counts::Beginning("keela-ask-".to_owned()), false),
            (&["d:", "a", "mine.desk.toml"], named(), true),
            (&["d:", "a", "mine.desk.toml", "x"], named(), true),
            (&["d:", "a", "notes.txt"], named(), false),
            (&["d:", "a"], named(), true),
        ] {
            assert_eq!(meets(area, &["d:", "a"], counts), wanted, "{area:?}");
        }

        assert!(Spot::unknown().is_reached(&Area(Some(Vec::new()))));
        assert!(Spot { ways: Some(Vec::new()), counts: Counts::All }.is_reached(&Area(None)));
    }

    /// Everything that a grant can say about one place, and what is beside that.
    #[test]
    #[cfg(unix)]
    fn no_way_to_a_place_is_missed() {
        use std::fs;
        use std::os::unix::fs::symlink;

        let folder = crate::folders::Temporary::new("areas").unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let work = folder.join("work");

        fs::create_dir_all(work.join("src")).unwrap();
        fs::create_dir_all(folder.join("home/.desk/deep")).unwrap();
        symlink("home", folder.join("one")).unwrap();
        symlink("../one/.desk", work.join("two")).unwrap();
        symlink("ring", work.join("ring")).unwrap();
        symlink("../home/.desk/later", work.join("later")).unwrap();
        fs::write(work.join("file"), "").unwrap();

        // The place itself has two names, too.
        let spot = Spot::new(&folder.join("one/.desk"), Counts::All);
        let whole = folder.display();

        for (path, wanted) in [
            ("..", true),
            ("../home", true),
            ("../home/.desk", true),
            ("../HOME/.Desk/", true),
            ("../home/./x/../.desk/new/file", true),
            ("../one", true),
            ("two", true),
            ("two/new", true),
            ("later", true),
            // Nobody can tell where these lead.
            ("ring", true),
            ("file/inside", true),
            (".", false),
            ("src", false),
            ("../home/.desks", false),
            ("../home/notes", false),
            ("missing/folder", false),
        ] {
            assert_eq!(spot.is_reached(&Area::of(&work, path)), wanted, "{path}");
            assert_eq!(spot.is_reached(&Area::of_pattern(&work, path)), wanted, "{path}");
        }

        for (pattern, wanted) in [
            ("../home/.des?/x", true),
            ("../home/[.]desk/x", true),
            ("../home/{.desk,a}/x", true),
            ("../home/@(.desk)/x", true),
            ("../home/\\.desk/x", true),
            ("../**", true),
            ("s*/../../home/.desk", true),
            ("$HOME/.desk", true),
            ("%USERPROFILE%/.desk", true),
            ("~somebody/.desk", true),
            ("!src", true),
            ("", true),
            ("/", true),
            ("/**", true),
            ("src/**", false),
            ("src/*.rs", false),
            ("*.rs", false),
            ("../home/notes/*.md", false),
        ] {
            assert_eq!(spot.is_reached(&Area::of_pattern(&work, pattern)), wanted, "{pattern}");
        }

        // An empty part does not lead out of the home.
        let home = home().unwrap();
        let settings = Spot::new(&home.join(".config/desk"), Counts::All);

        for (path, wanted) in [
            ("~/.config/desk/x", true),
            ("~//.config/desk/x", true),
            ("~/.//.config//./desk/x", true),
            ("~///", true),
            ("~//.config/d*", true),
            ("~//.config/other", false),
        ] {
            assert_eq!(settings.is_reached(&Area::of_pattern(&work, path)), wanted, "{path}");
        }

        // What is a pattern for an agent is a name for a program.

        assert!(!spot.is_reached(&Area::of(&work, "../home/.des?")));
        assert!(spot.is_reached(&Area::of(&work, &format!("{whole}/home/.desk"))));
        assert!(!spot.is_reached(&Area::of(&work, &format!("{whole}/other"))));

        // By the folder alone, as on macOS where `/System/Volumes/Data` has everything a second time.
        let by_folder = |spot: Spot| {
            let ways = spot.ways.unwrap().into_iter().filter(|way| way.from != From::Root);

            Spot { ways: Some(ways.collect()), counts: Counts::All }
        };

        let spot = by_folder(spot);

        for (path, wanted) in [
            ("../home/.desk/new", true),
            ("two", true),
            ("..", true),
            ("src", false),
            ("new", false),
        ] {
            assert_eq!(spot.is_reached(&Area::of(&work, path)), wanted, "{path}");
        }
    }

    #[test]
    fn a_limit_of_an_agent_closes_what_is_in_it_by_every_name() {
        let around = crate::folders::Temporary::new("closed").unwrap();
        let work = around.path().join("work");

        fs::create_dir_all(work.join("sub/keys/a")).unwrap();

        let whole = |path: &str| work.join(path).to_str().unwrap().to_owned();

        let found = |kind: &str, open: &str, closed: &str| {
            let permission = |kind: &str, field: &str, path: &str| {
                let list = serde_json::json!({ "list": [{ "text": path }] });
                let fields = serde_json::json!([{ "name": field, "value": list }]);
                let block = serde_json::json!({ "kind": kind, "name": "", "fields": fields });

                serde_json::json!({ "name": kind, "value": { "block": block } })
            };

            let fields = [permission("allow", kind, open), permission("deny", "read", closed)];
            let agent = serde_json::json!({ "kind": "agent", "name": "a", "fields": fields });

            closed_by_itself(&work, &serde_json::from_value(agent).unwrap()).map(str::to_owned)
        };

        for (open, closed) in [
            (&*whole("sub/keys/a"), "sub/keys"),
            ("sub/keys/a", &*whole("sub/keys")),
            ("sub/keys", "./sub/keys/**"),
            ("sub/keys/new", "sub/keys"),
            ("~/notes/a", "~/notes"),
        ] {
            assert_eq!(found("read", open, closed).as_deref(), Some(open), "{open} {closed}");
            assert_eq!(found("write", open, closed).as_deref(), Some(open), "{open} {closed}");
        }

        assert_eq!(found("read", "docs", &whole("..")).as_deref(), Some("docs"));
        assert_eq!(found("read", "/srv", ".").as_deref(), Some("."));

        for (open, closed) in [
            ("sub", "sub/keys"),
            ("sub/keys", "sub/keys/a"),
            ("sub/keys2", "sub/keys"),
            ("sub/keys", "keys"),
            ("sub/keys", "sub/*.pem"),
        ] {
            assert_eq!(found("read", open, closed), None, "{open} {closed}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_link_does_not_open_what_a_limit_closes() {
        let around = crate::folders::Temporary::new("closed-link").unwrap();
        let keys = around.path().join("keys");

        fs::create_dir(&keys).unwrap();
        std::os::unix::fs::symlink(&keys, around.path().join("link")).unwrap();

        let area = |name: &str| Area::of_pattern(around.path(), name);

        assert!(area("link/a").is_in(&area("keys")));
        assert!(!area("keys").is_in(&area("link/a")));
    }
}
