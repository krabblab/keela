//! The files of a target are read within limits, and what is not read is named.

use std::fs;
use std::path::PathBuf;

use keela_host::{Gathered, gather};
use keela_target::{Description, Left, Scope};
use serde_json::{from_value, json};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("keela-existing-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);

        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(folder.join("root")).unwrap();

        Self(folder)
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join("root").join(path);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn gather(&self) -> Gathered {
        gather(&self.0.join("root"), &desk(), Scope::Project).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn desk() -> Description {
    let place = |scope, path| json!({ "scope": scope, "path": path });

    from_value(json!({
        "name": "desk", "title": "Desk", "version": "1", "features": [], "options": [], "places": [],
        "reads": [
            place("project", ".desk/"),
            place("project", ".desk-more/"),
            place("project", ".desk/agents/"),
            place("project", "DESK.md"),
            place("home", "private/")
        ]
    }))
    .unwrap()
}

fn paths(found: &Gathered) -> Vec<&str> {
    found.files.iter().map(|file| file.path.as_str()).collect()
}

fn left(found: &Gathered) -> Vec<String> {
    said(&found.left)
}

fn places_left(found: &Gathered) -> Vec<String> {
    said(&found.places_left)
}

fn said(left: &[Left]) -> Vec<String> {
    left.iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

#[test]
fn only_the_places_of_a_target_are_read_and_each_once() {
    let folder = Folder::new("places");

    for path in
        ["DESK.md", ".desk/a.md", ".desk/agents/b.md", ".desk-more/c.md", "private/d.md", "e.md"]
    {
        folder.write(path, b"text");
    }

    let found = folder.gather();

    assert_eq!(paths(&found), [".desk-more/c.md", ".desk/a.md", ".desk/agents/b.md", "DESK.md"]);
    assert_eq!(left(&found), [""; 0]);
}

#[test]
fn what_cannot_be_read_is_named() {
    let folder = Folder::new("left");

    folder.write(".desk/bytes.md", b"\xff\xfe");
    folder.write(".desk/large.md", &vec![b'a'; 1_000_001]);
    folder.write(".desk/zero.md", b"a\0b");
    folder.write(&format!(".desk/{}deep.md", "a/".repeat(20)), b"text");

    let found = folder.gather();
    let left = left(&found);

    assert_eq!(paths(&found), [""; 0]);
    assert_eq!(left.len(), 4, "{left:?}");
    assert!(left[0].ends_with("it is too deep inside of other folders"), "{left:?}");
    assert_eq!(left[1], ".desk/bytes.md: it is no text");
    assert_eq!(left[2], ".desk/large.md: it is too large");
    assert_eq!(left[3], ".desk/zero.md: it is no text");
}

#[test]
fn too_many_files_end_in_one_line() {
    let folder = Folder::new("many");

    for number in 0..1_100 {
        folder.write(&format!(".desk/{number:04}.md"), b"text");
    }

    let found = folder.gather();

    assert_eq!(found.files.len(), 1_000);
    assert_eq!(found.left.len(), 51);
    assert_eq!(found.left[50].what, "50 more files");
}

#[test]
fn a_folder_with_too_much_in_it_is_left_out() {
    let folder = Folder::new("entries");

    folder.write(".desk/a.md", b"text");
    folder.write(".desk/big/a/b", b"text");
    folder.write(".desk/later/b.md", b"text");

    for number in 0..5_000 {
        fs::create_dir(folder.0.join(format!("root/.desk/big/{number}"))).unwrap();
    }

    let found = folder.gather();

    assert_eq!(paths(&found), [".desk/a.md", ".desk/later/b.md"]);
    assert_eq!(left(&found), [".desk/big: there are too many files"]);
}

#[cfg(unix)]
#[test]
fn a_link_reaches_nothing_outside() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let folder = Folder::new("links");
    let desk = folder.0.join("root/.desk");

    fs::write(folder.0.join("key"), "secret").unwrap();
    folder.write(".desk/a.sh", b"text");
    folder.write("shared.md", b"shared");
    fs::set_permissions(desk.join("a.sh"), fs::Permissions::from_mode(0o755)).unwrap();

    symlink("../../key", desk.join("outside.md")).unwrap();
    symlink(folder.0.join("key"), desk.join("whole.md")).unwrap();
    symlink("../shared.md", desk.join("inside.md")).unwrap();
    symlink(".", desk.join("round")).unwrap();

    let found = folder.gather();

    assert_eq!(paths(&found), [".desk/a.sh", ".desk/inside.md"]);
    assert!(found.files[0].is_executable && !found.files[1].is_executable);

    assert_eq!(
        left(&found),
        [
            ".desk/outside.md: it is a link that leads elsewhere",
            ".desk/round: it is a link to a folder",
            ".desk/whole.md: it is a link that leads elsewhere",
        ]
    );
}

#[test]
fn a_place_that_cannot_be_read_as_a_whole_is_kept_apart() {
    let folder = Folder::new("whole");

    folder.write(".desk-more/a.png", b"\0");

    for number in 0..5_001 {
        folder.write(&format!(".desk/{number}"), b"");
    }

    let found = folder.gather();

    assert_eq!(places_left(&found), [".desk: there are too many files"]);
    assert_eq!(left(&found), [".desk-more/a.png: it is no text"]);
}

/// A target can keep its files beside keys and old conversations.
#[test]
fn a_pattern_reads_only_the_files_that_fit() {
    let folder = Folder::new("pattern");

    for path in [
        ".pen/deep.pen.toml",
        ".pen/pen.toml",
        ".pen/.pen.toml",
        ".pen/keys.json",
        ".pen/old/fast.pen.toml",
        ".pen/folder.pen.toml/inner.md",
    ] {
        folder.write(path, b"text");
    }

    folder.write(".pen/large.pen.toml", &vec![b'a'; 1_000_001]);

    let place = |path| json!({ "scope": "project", "path": path });

    let mut pen = desk();

    pen.reads = from_value(json!([
        place(".pen/pen.toml"),
        place(".pen/*.toml"),
        place(".pen/*.pen.toml"),
        place(".gone/*.toml")
    ]))
    .unwrap();

    let found = gather(&folder.0.join("root"), &pen, Scope::Project).unwrap();

    assert_eq!(paths(&found), [".pen/.pen.toml", ".pen/deep.pen.toml", ".pen/pen.toml"]);

    pen.reads.remove(1);

    let found = gather(&folder.0.join("root"), &pen, Scope::Project).unwrap();

    assert_eq!(paths(&found), [".pen/deep.pen.toml", ".pen/pen.toml"]);

    assert_eq!(
        places_left(&found),
        [".pen/folder.pen.toml: it is no file", ".pen/large.pen.toml: it is too large"]
    );

    // A folder around it reads what is inside, and names nothing twice.
    pen.reads.push(from_value(place(".pen/")).unwrap());

    let found = gather(&folder.0.join("root"), &pen, Scope::Project).unwrap();

    assert!(paths(&found).contains(&".pen/folder.pen.toml/inner.md"), "{:?}", paths(&found));
    assert_eq!(found.files.len(), 6);
    assert_eq!(found.places_left.len(), 2);
    assert_eq!(left(&found), [""; 0]);
}

/// Folders are full of files that nobody misses. The settings of a target are none of them.
#[test]
fn no_number_of_files_hides_a_place_of_a_target() {
    let folder = Folder::new("places-first");

    for number in 0..1_100 {
        folder.write(&format!(".desk/{number:04}.md"), b"text");
        folder.write(&format!(".desk/agents/{number:04}.png"), b"\0");
    }

    folder.write(".desk/zero.toml", b"a\0b");
    folder.write(".desk/desk.toml", b"text");

    for number in 0..60 {
        folder.write(&format!(".desk/{number}.desk.toml"), b"\0");
    }

    let mut target = desk();
    let place = |path| json!({ "scope": "project", "path": path });

    target.reads.extend(
        from_value::<Vec<_>>(json!([
            place(".desk/zero.toml"),
            place(".desk/desk.toml"),
            place(".desk/*.desk.toml")
        ]))
        .unwrap(),
    );

    let found = gather(&folder.0.join("root"), &target, Scope::Project).unwrap();

    assert_eq!(found.files.len(), 1_000);
    assert!(paths(&found).contains(&".desk/desk.toml"));
    assert_eq!(found.places_left.len(), 61);
    assert_eq!(places_left(&found)[0], ".desk/zero.toml: it is no text");
    assert_eq!(found.left.len(), 51);
}
