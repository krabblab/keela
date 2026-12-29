//! Projects on this machine: which files are read, and which never are.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use keela_types::{
    MAX_REPOSITORIES, Project, ProjectError, check, is_usable, wrong_address, wrong_folder,
};

/// A folder that goes away with the test.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("keela-types-{name}-{}", std::process::id()));

        let _ = fs::remove_dir_all(&root);

        fs::create_dir_all(&root).unwrap();

        Self(root)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn errors(entry: &Path) -> Vec<String> {
    let project = Project::open(entry).unwrap();

    check(&project).iter().map(|problem| project.describe(problem)).collect()
}

#[test]
fn a_project_is_the_folder_of_its_main_file() {
    let place = Place::new("folder");
    let main = place.write("setup/main.keela", "use team.names\n\nconst first = names.first\n");

    place.write("setup/team/names.keela", "pub const first = second\nconst second = \"ada\"\n");

    assert_eq!(errors(&main), [""; 0]);

    // The other file has a folder of its own, where the path means nothing.
    let other = place.write("setup/team/other.keela", "use team.names\n");

    assert_eq!(
        errors(&other),
        ["other.keela:1:5: there is no file `team/names.keela` or `team.keela`. Paths start at \
          the folder of `other.keela`, the file that began"]
    );
}

#[test]
fn mistakes_come_from_every_file_and_name_it() {
    let place = Place::new("mistakes");
    let main = place.write("main.keela", "use team.names\n\nconst first: Int = names.first\n");

    place.write("team/names.keela", "pub const first = \"ada\"\nconst second: Int = \"bob\"\n");

    assert_eq!(
        errors(&main),
        [
            "main.keela:3:20: expected an Int, found a String. Read a number from it, as in \
             `.int() else 0`",
            "team/names.keela:2:21: expected an Int, found a String. Read a number from it, as in \
             `.int() else 0`",
        ]
    );
}

#[test]
fn a_file_that_cannot_be_the_main_one_says_why() {
    let place = Place::new("main");

    let missing = Project::open(&place.0.join("main.keela")).unwrap_err();

    assert!(matches!(missing, ProjectError::Missing(_)), "{missing}");

    for name in ["main.txt", "Main.keela", "my-setup.keela"] {
        let wrong = Project::open(&place.write(name, "")).unwrap_err();

        assert!(matches!(wrong, ProjectError::Name(_)), "{wrong}");
    }

    fs::create_dir(place.0.join("folder.keela")).unwrap();

    let folder = Project::open(&place.0.join("folder.keela")).unwrap_err();

    assert!(matches!(folder, ProjectError::Unreadable { .. }), "{folder}");
}

#[test]
fn a_name_in_other_letters_is_another_file_everywhere() {
    let place = Place::new("letters");
    let main = place.write("main.keela", "use team.names\n");

    // macOS and Windows would find it.
    place.write("Team/Names.keela", "");

    assert!(errors(&main)[0].contains("there is no file"), "{:?}", errors(&main));
}

#[test]
fn an_import_that_cannot_be_read_is_an_error_at_its_line() {
    let place = Place::new("unreadable");
    let main = place.write("main.keela", "use team.folder\nuse team.bytes\nuse team.large\n");

    fs::create_dir_all(place.0.join("team/folder.keela")).unwrap();
    fs::write(place.0.join("team/bytes.keela"), [0xff, 0xfe]).unwrap();

    // The limit falls into the middle of a character.
    place.write("team/large.keela", &format!("#{}", "é".repeat(2 * 1024 * 1024 + 1)));

    assert_eq!(
        errors(&main),
        [
            "main.keela:1:5: `team/folder.keela` cannot be read: it is not a file. Rename what is \
             there, or write the file",
            "main.keela:2:5: `team/bytes.keela` cannot be read: it is not text. Save it as UTF-8",
            "main.keela:3:5: `team/large.keela` cannot be read: it is larger than 4194304 bytes. \
             Split it into smaller files",
        ]
    );
}

#[test]
fn an_import_with_a_mistake_is_told_once() {
    let place = Place::new("once");

    let main = place.write(
        "main.keela",
        "use team.hidden\nuse team.Hidden\n\nconst a = hidden\nconst b = hidden + 1\n\
         const c: Hidden = Hidden { a = 1 }\n",
    );

    place.write("team.keela", "const hidden = 1\nrecord Hidden { a: Int }\n");

    let found = errors(&main);

    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|error| error.contains("is private to")), "{found:?}");
}

#[cfg(unix)]
#[test]
fn a_link_leads_nowhere_outside_of_the_project() {
    let place = Place::new("links");
    let main = place.write("project/main.keela", "use team.names\n");

    place.write("outside/names.keela", "pub const first = \"ada\"\n");
    std::os::unix::fs::symlink(place.0.join("outside"), place.0.join("project/team")).unwrap();

    assert_eq!(
        errors(&main),
        [
            "main.keela:1:5: `team/names.keela` cannot be read: a link leads out of the project. Put a \
          copy of the file into the project"
        ]
    );

    // Inside of the project it is fine.
    fs::remove_file(place.0.join("project/team")).unwrap();
    place.write("project/real/names.keela", "pub const first = \"ada\"\n");
    std::os::unix::fs::symlink(place.0.join("project/real"), place.0.join("project/team")).unwrap();

    assert_eq!(errors(&main), [""; 0]);
}

#[test]
fn an_address_is_one_that_runs_nothing_and_tells_nothing() {
    for right in [
        "https://github.com/ada/setup",
        "https://git.example.com:8443/~ada/setup.git",
        "ssh://git@github.com/ada/setup.git",
        "ssh://example.com:2222/srv/setup",
    ] {
        assert_eq!(wrong_address(right), None, "{right}");
    }

    for (wrong, why) in [
        ("", "begins with"),
        ("--upload-pack=touch x", "begins with"),
        ("ext::sh -c id", "begins with"),
        ("https::https://github.com/ada/setup", "begins with"),
        ("http://github.com/ada/setup", "begins with"),
        ("HTTPS://github.com/ada/setup", "begins with"),
        ("git://github.com/ada/setup", "begins with"),
        ("file:///home/ada/setup", "begins with"),
        ("/home/ada/setup", "begins with"),
        ("../setup", "begins with"),
        ("C:\\setup", "begins with"),
        ("git@github.com:ada/setup.git", "short address"),
        ("https://hunter2@github.com/ada/setup", "password"),
        ("https://ada:hunter2@github.com/ada/setup", "password"),
        ("https://ada:hun/ter2@github.com/ada/setup", "no host"),
        ("ssh://ada:hunter2@github.com/ada/setup", "password"),
        ("ssh://-oProxyCommand=id@github.com/ada", "password"),
        ("ssh://-oProxyCommand=id/ada", "no host"),
        ("ssh://github.com:ada/setup", "no host"),
        ("https://github.com:99999/ada", "no host"),
        ("https:///ada", "no host"),
        ("https://github.com", "no repository"),
        ("https://github.com//", "no repository"),
        ("https://github.com/ada/setup?key=hunter2", "`?`"),
        ("https://github.com/ada/setup#main", "`#`"),
        ("https://github.com/../setup", "a path"),
        ("https://github.com/ada/-setup", "a path"),
        ("https://github.com/ada/set up", "a path"),
        ("https://github.com/ada/$(id)", "a path"),
        ("https://github.com/ada/\u{1b}[2J", "a path"),
        ("https://github.com/ada/s\u{e9}tup", "a path"),
    ] {
        let (said, help) = wrong_address(wrong).unwrap_or_else(|| panic!("{wrong} is taken"));

        assert!(said.contains(why), "{wrong}: {said}");
        assert!(!format!("{said}{help}").contains("hunter2"), "{said} {help}");
    }

    assert!(wrong_address(&format!("https://github.com/{}", "a".repeat(500))).is_some());
}

#[test]
fn a_folder_has_one_name_that_leads_nowhere_else() {
    for right in ["setups", "setups/My Team/v1.2", ".github/keela", "c++/a_b-c"] {
        assert_eq!(wrong_folder(right), None, "{right}");
    }

    for wrong in [
        "",
        "/",
        "/setups",
        "setups/",
        "a//b",
        ".",
        "./setups",
        "setups/..",
        "../setups",
        "a/ b",
        "a /b",
        "a\\b",
        "a\nb",
        "a\"b",
        "a\u{1b}[2J",
        "$(id)",
        "s\u{e9}tups",
    ] {
        assert!(wrong_folder(wrong).is_some(), "{wrong:?}");
    }

    assert!(wrong_folder(&"a".repeat(501)).is_some());
}

#[test]
fn a_use_finds_only_names_that_are_the_same_on_every_system() {
    for right in ["main.keela", "team/reviewer_2.keela", "team/aB.keela"] {
        assert!(is_usable(right), "{right}");
    }

    for wrong in [
        "main.txt",
        ".keela",
        "/main.keela",
        "../main.keela",
        "team/../main.keela",
        "team//main.keela",
        "Team/main.keela",
        "my-team/main.keela",
        ".git/main.keela",
        "team\\main.keela",
        "main.KEELA",
        "ma\u{ef}n.keela",
    ] {
        assert!(!is_usable(wrong), "{wrong}");
    }
}

#[test]
fn a_project_has_so_many_imports_and_no_more() {
    let place = Place::new("imports");

    let import = |number: usize| {
        format!(
            "import a{number} {{ git = \"https://example.com/a\", revision = \"{}\" }}\n",
            "a".repeat(40)
        )
    };

    let main = place.write("main.keela", &(0..60).map(import).collect::<String>());
    let found = errors(&main);

    assert_eq!(found.len(), MAX_REPOSITORIES + 1);

    assert_eq!(
        found[MAX_REPOSITORIES],
        "main.keela:51:8: this is more than the 50 imports of a project. Remove those that nothing uses"
    );
}

#[test]
fn every_own_file_sees_an_import_and_an_imported_one_sees_only_its_own() {
    let revision = "a".repeat(40);
    let git = "https://example.com/ada";
    let import = |name| format!("import {name} {{ git = \"{git}\", revision = \"{revision}\" }}\n");

    let load = |files: &[(&str, &str)]| {
        let own =
            [("main", import("ada") + &import("bob") + "use team\n"), ("team", String::new())];
        let own = own.into_iter().map(|(name, text)| (name.to_owned(), text));
        let more = files.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned()));

        let project = Project::load(&own.chain(more).collect::<HashMap<_, _>>(), "main").unwrap();
        let used = project.repositories().map(|repository| repository.name.clone()).collect();
        let errors = check(&project).iter().map(|problem| project.describe(problem)).collect();

        (used, errors)
    };

    let (used, errors): (Vec<_>, Vec<String>) = load(&[
        ("team", "use ada.style.rules\n\nconst mine = rules\n"),
        ("ada:style", "pub const rules = \"Be brief.\"\n"),
        ("bob:style", ""),
    ]);

    assert_eq!((used, errors), (vec!["ada".to_owned()], Vec::new()), "nothing of `bob` is used");

    let (_, errors): (Vec<String>, Vec<_>) = load(&[
        ("team", "use ada.style\n"),
        ("private", "pub const key = \"\"\n"),
        ("ada:style", "use private.key\nuse bob.style\nuse main\n"),
        ("bob:style", ""),
    ]);

    assert_eq!(
        errors,
        [
            "ada:style.keela:1:5: there is no file `ada:private/key.keela` or `ada:private.keela`. Paths \
             in `ada` start at the top of its repository",
            "ada:style.keela:2:5: there is no file `ada:bob/style.keela` or `ada:bob.keela`. Paths in \
             `ada` start at the top of its repository",
            "ada:style.keela:3:5: there is no file `ada:main.keela`. Paths in `ada` start at the top of \
             its repository",
        ]
    );
}
