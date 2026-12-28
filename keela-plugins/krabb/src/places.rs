//! Where a file for `krabb import` is, for one project and for a person.
//!
//! Krabb reads its own configuration from another place, and changes that by itself. A setup never touches it.
//! See <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/krabfile.md>.

use keela_target::{Existing, Hiding, Location, Scope};

pub const KRABBFILE: &str = "Krabbfile";

/// What Krabb 0.1.4 calls it. Later ones read it only where there is no `Krabbfile`.
pub const KRABFILE: &str = "Krabfile";

pub fn written() -> Vec<Location> {
    each(&[KRABBFILE])
}

pub fn read() -> Vec<Location> {
    each(&[KRABBFILE, KRABFILE])
}

/// Krabb looks for the old name when nobody gives it one.
pub fn hiding() -> Vec<Hiding> {
    let of = |scope| Hiding {
        scope,
        path: KRABFILE.to_owned(),
        hides: KRABBFILE.to_owned(),
        why: "Krabb 0.1.4 imports that one when a command names no file".to_owned(),
    };

    [Scope::Project, Scope::Home].map(of).into()
}

/// The file that counts, and the one that does not because of it.
pub fn chosen(files: &[Existing]) -> (Option<&Existing>, Option<&Existing>) {
    let find = |path: &str| files.iter().find(|file| file.path == path);

    match (find(KRABBFILE), find(KRABFILE)) {
        (Some(file), old) => (Some(file), old),
        (None, old) => (old, None),
    }
}

fn each(paths: &[&str]) -> Vec<Location> {
    let of = |scope| paths.iter().map(move |path| Location { scope, path: (*path).to_owned() });

    [Scope::Project, Scope::Home].into_iter().flat_map(of).collect()
}
