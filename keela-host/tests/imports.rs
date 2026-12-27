//! Fetching repositories, also those that somebody made to do harm.
#![cfg(unix)]

mod repository;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use keela_host::{
    Fetched, Imports, ImportsError, Kept, LOCK_FILE, Pins, Place as From, Take, checksum,
};

use repository::{HOST, Repositories};

/// Repositories, and a place to fetch them to.
struct Place {
    repositories: Repositories,
    imports: Imports,
}

const ADDRESS: &str = "https://git.test/ada";

const TAKE: Take = Take {
    is_usable: |path| !path.contains(['-', ' ', '\\', '\u{fffd}']) && !path.contains(".."),
    ending: ".keela",
    most_files: 20,
    most_bytes: 2_000,
    most_file_bytes: 1_000,
};

impl Place {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("imports-{name}"));
        let repositories = Repositories::new(&folder);
        let imports = Imports::in_folder(folder.join("imports"), repositories.git());

        Self { repositories, imports }
    }

    fn folder(&self) -> PathBuf {
        self.repositories.0.join("imports")
    }

    fn fetch(&self, name: &str, revision: &str) -> Result<Fetched, ImportsError> {
        self.fetch_folder(name, revision, None)
    }

    fn fetch_folder(
        &self,
        name: &str,
        revision: &str,
        folder: Option<&str>,
    ) -> Result<Fetched, ImportsError> {
        let git = format!("{HOST}{name}");

        self.imports.begin().unwrap().fetch(From { git: &git, revision, folder }, &TAKE)
    }

    fn error(&self, name: &str, revision: &str) -> String {
        self.fetch(name, revision).unwrap_err().to_string()
    }

    fn find(&self, name: &str, reference: Option<&str>) -> Result<(String, String), String> {
        let found = self.imports.begin().unwrap().find(&format!("{HOST}{name}"), reference);

        found.map(|commit| (commit.revision, commit.reference)).map_err(|error| error.to_string())
    }

    /// What is in the folder after all is done.
    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.folder()).unwrap().flatten();

        let mut names: Vec<_> =
            entries.map(|entry| entry.file_name().into_string().unwrap()).collect();

        names.retain(|name| name != ".lock");
        names.sort();
        names
    }
}

/// The top of a repository.
fn top<'a>(git: &'a str, revision: &'a str) -> From<'a> {
    From { git, revision, folder: None }
}

fn paths(fetched: &Fetched) -> Vec<&str> {
    fetched.texts.keys().map(String::as_str).collect()
}

fn left(fetched: &Fetched) -> Vec<String> {
    fetched.left.iter().map(|left| format!("{}: {}", left.what, left.why)).collect()
}

#[test]
fn a_commit_is_fetched_with_its_keela_files_alone() {
    let place = Place::new("whole");
    let ada = place.repositories.add("ada");

    let first = ada.commit(&[
        ("team/style.keela", "pub const rules = \"Be brief.\"\n"),
        ("main.keela", "use team.style\n"),
        ("README.md", "# Setup\n"),
    ]);

    let second = ada.commit(&[("main.keela", "use team.style.rules\n")]);
    let fetched = place.fetch("ada", &first).unwrap();

    assert_eq!(paths(&fetched), ["main.keela", "team/style.keela"]);
    assert_eq!(fetched.texts["main.keela"], "use team.style\n");
    assert_eq!(left(&fetched), [""; 0]);

    // This is what `sha256sum main.keela team/style.keela | sha256sum` says.
    let list = format!(
        "{}  main.keela\n{}  team/style.keela\n",
        checksum(b"use team.style\n"),
        checksum(b"pub const rules = \"Be brief.\"\n")
    );

    assert_eq!(fetched.sha256, checksum(list.as_bytes()));
    assert_ne!(place.fetch("ada", &second).unwrap().sha256, fetched.sha256);
    assert_eq!(place.files(), [""; 0], "nothing stays before somebody keeps it");
}

#[test]
fn what_is_kept_is_compared_each_time() {
    let place = Place::new("kept");
    let ada = place.repositories.add("ada");
    let revision = ada.commit(&[("main.keela", "")]);

    assert_eq!(place.imports.texts(top(ADDRESS, "b"), &checksum(b"")).unwrap(), Kept::Missing);
    assert!(!place.folder().exists(), "looking makes no folder");

    let fetched = place.fetch("ada", &revision).unwrap();

    place.imports.change().unwrap().keep(top(ADDRESS, &revision), &fetched).unwrap();

    assert_eq!(
        place.imports.texts(top(ADDRESS, &revision), &fetched.sha256).unwrap(),
        Kept::Same(fetched.texts.clone())
    );

    assert_eq!(place.imports.texts(top(ADDRESS, &revision), "../imports").unwrap(), Kept::Missing);

    // The same files say nothing about another repository, or another commit of this one.
    let other = "https://git.test/bob";

    assert_eq!(place.imports.texts(top(other, &revision), &fetched.sha256).unwrap(), Kept::Missing);

    assert_eq!(
        place.imports.texts(top(ADDRESS, &"a".repeat(40)), &fetched.sha256).unwrap(),
        Kept::Missing
    );

    let path = place.folder().join(&place.files()[0]);

    for changed in ["{\"main.keela\":\"allow {}\"}", "{}", "{\"main.keela\":", ""] {
        fs::write(&path, changed).unwrap();

        assert_eq!(
            place.imports.texts(top(ADDRESS, &revision), &fetched.sha256).unwrap(),
            Kept::Changed,
            "{changed}"
        );
    }

    fs::set_permissions(place.folder(), fs::Permissions::from_mode(0o755)).unwrap();

    let error =
        place.imports.texts(top(ADDRESS, &revision), &fetched.sha256).unwrap_err().to_string();

    assert!(error.contains("is not closed to other people"), "{error}");
}

#[test]
fn a_name_becomes_the_commit_that_it_stands_for_now() {
    let place = Place::new("names");
    let ada = place.repositories.add("ada");
    let first = ada.commit(&[("main.keela", "")]);

    ada.run(&["tag", "v1"], "");
    ada.run(&["tag", "--annotate", "v2", "--message=Two"], "");
    ada.run(&["tag", "both"], "");
    ada.run(&["branch", "both"], "");
    ada.run(&["branch", "old/main"], "");

    let second = ada.commit(&[("main.keela", "// Two.\n")]);
    let found = |revision: &str, name: &str| Ok((revision.to_owned(), name.to_owned()));

    assert_eq!(place.find("ada", None), found(&second, "refs/heads/main"));
    assert_eq!(place.find("ada", Some("HEAD")), found(&second, "refs/heads/main"));
    assert_eq!(place.find("ada", Some("main")), found(&second, "refs/heads/main"));
    assert_eq!(place.find("ada", Some("old/main")), found(&first, "refs/heads/old/main"));
    assert_eq!(place.find("ada", Some("v1")), found(&first, "refs/tags/v1"));

    assert_eq!(
        place.find("ada", Some("v2")),
        found(&first, "refs/tags/v2"),
        "the commit, not the tag"
    );

    assert_eq!(place.find("ada", Some("refs/tags/both")), found(&first, "refs/tags/both"));

    for (name, why) in [
        ("both", "it has a branch and a tag `both`. Write `refs/heads/both` or `refs/tags/both`"),
        ("mai", "it has no branch and no tag `mai`. A commit is named by all 40 digits of its ID"),
        (
            "--upload-pack=id",
            "it has no branch and no tag `--upload-pack=id`. A commit is named by all 40 digits of its ID",
        ),
        ("*", "`*` is no name of a branch or a tag. Write it as in `main` or `v1.2`"),
        ("", "`` is no name of a branch or a tag. Write it as in `main` or `v1.2`"),
    ] {
        assert_eq!(place.find("ada", Some(name)), Err(why.to_owned()));
    }

    place.repositories.add("empty");

    assert_eq!(place.find("empty", None), Err("it has no commit yet".to_owned()));

    let error = place.find("bob", None).unwrap_err();

    assert!(error.starts_with("Git says: "), "{error}");
}

#[test]
fn nothing_that_is_no_plain_text_counts() {
    let place = Place::new("strange");
    let ada = place.repositories.add("ada");
    let text = ada.blob("pub const a = 1\n");
    let to = ada.blob("/etc/passwd");
    let large = ada.blob(&"a".repeat(1_001));
    let lfs = ada.blob("version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 1\n");
    let binary = ada.run(&["hash-object", "-w", "--stdin"], "\u{0}");
    let other = "a".repeat(40);

    fs::write(ada.0.join("bytes"), [0xff, 0xfe]).unwrap();

    let bytes = ada.run(&["hash-object", "-w", "bytes"], "");

    let revision = ada.commit_tree(&format!(
        "100644 blob {text}\tgood.keela\n\
         100755 blob {text}\trunnable.keela\n\
         100644 blob {binary}\tzero.keela\n\
         120000 blob {to}\tlink.keela\n\
         120000 blob {to}\tlink\n\
         160000 commit {other}\tmodule.keela\n\
         100644 blob {large}\tlarge.keela\n\
         100644 blob {lfs}\tlfs.keela\n\
         100644 blob {bytes}\tbytes.keela\n\
         100644 blob {text}\tmy-setup.keela\n\
         100644 blob {text}\tback\\slash.keela\n"
    ));

    let fetched = place.fetch("ada", &revision).unwrap();

    assert_eq!(paths(&fetched), ["good.keela", "runnable.keela", "zero.keela"]);

    let mut left = left(&fetched);

    left.sort();

    assert_eq!(
        left,
        [
            "back\\slash.keela: no `use` can name it",
            "bytes.keela: it is not text",
            "large.keela: it is too large",
            "lfs.keela: it is in Git LFS, which Keela does not use",
            "link.keela: it is a link",
            "module.keela: it is another repository",
            "my-setup.keela: no `use` can name it",
        ]
    );
}

#[test]
fn two_names_that_only_some_systems_tell_apart_are_two_files_everywhere() {
    let place = Place::new("letters");
    let ada = place.repositories.add("ada");
    let (one, two) = (ada.blob("// One.\n"), ada.blob("// Two.\n"));

    let revision =
        ada.commit_tree(&format!("100644 blob {one}\taB.keela\n100644 blob {two}\tab.keela\n"));

    let fetched = place.fetch("ada", &revision).unwrap();

    place.imports.change().unwrap().keep(top(ADDRESS, &revision), &fetched).unwrap();

    let Kept::Same(texts) = place.imports.texts(top(ADDRESS, &revision), &fetched.sha256).unwrap()
    else {
        panic!("it was kept just now")
    };

    assert_eq!(
        (texts["aB.keela"].as_str(), texts["ab.keela"].as_str()),
        ("// One.\n", "// Two.\n")
    );

    assert_eq!(place.files().len(), 1, "no name of a file from the repository is there");
}

/// Writes a tree that Git would not make itself.
fn raw_tree(ada: &repository::Repository, entries: &[(&str, &str, &str)]) -> String {
    let mut bytes = Vec::new();

    for (mode, name, id) in entries {
        bytes.extend(format!("{mode} {name}\0").into_bytes());

        bytes.extend(
            (0..id.len()).step_by(2).map(|at| u8::from_str_radix(&id[at..at + 2], 16).unwrap()),
        );
    }

    fs::write(ada.0.join(".git/tree"), bytes).unwrap();

    ada.run(&["hash-object", "-t", "tree", "--literally", "-w", ".git/tree"], "")
}

#[test]
fn a_tree_that_was_made_to_do_harm_does_none() {
    let place = Place::new("harm");
    let ada = place.repositories.add("ada");
    let text = ada.blob("pub const a = 1\n");
    let inner = raw_tree(&ada, &[("100644", "evil.keela", &text)]);

    let tree = raw_tree(
        &ada,
        &[
            ("40000", "..", &inner),
            ("40000", ".git", &inner),
            ("100644", "/etc/evil.keela", &text),
            ("100644", "main.keela", &text),
        ],
    );

    let revision = ada.commit_of(&tree);
    let fetched = place.fetch("ada", &revision).unwrap();

    assert!(paths(&fetched).iter().all(|path| !path.contains("..")), "{:?}", paths(&fetched));
    assert!(left(&fetched).contains(&"../evil.keela: no `use` can name it".to_owned()));
    assert!(!place.repositories.0.join("evil.keela").exists());

    let twice =
        raw_tree(&ada, &[("100644", "main.keela", &text), ("100644", "main.keela", &inner)]);

    let twice = ada.commit_of(&twice);

    assert_eq!(
        place.error("ada", &twice),
        "it has two files with the name `main.keela`, so nobody can say which one counts. Tell its owner"
    );
}

#[test]
fn a_repository_has_a_limit_for_everything() {
    let place = Place::new("limits");
    let ada = place.repositories.add("ada");
    let text = ada.blob(&"a".repeat(900));

    let many = |count: usize, id: &str| {
        (0..count).map(|number| format!("100644 blob {id}\ta{number}.keela\n")).collect::<String>()
    };

    let long = ada.commit_tree(&many(3, &text));

    assert_eq!(
        place.error("ada", &long),
        "its Keela files have more than 2000 bytes. Keep the setup in a repository of its own"
    );

    let empty = ada.blob("");
    let many = ada.commit_tree(&many(21, &empty));

    assert_eq!(
        place.error("ada", &many),
        "it has more than 20 files that a `use` can name. Keep the setup in a repository of its own"
    );

    // Ten folders of ten in each other, down to more files than anybody can list.
    let mut tree = ada.run(&["mktree"], &format!("100644 blob {empty}\ta.txt\n"));

    for _ in 0..8 {
        let lines: String = (0..10).map(|at| format!("040000 tree {tree}\tfolder{at}\n")).collect();

        tree = ada.run(&["mktree"], &lines);
    }

    let endless = ada.commit_of(&tree);

    assert_eq!(
        place.error("ada", &endless),
        "it has too many files to look at. Keep the setup in a repository of its own"
    );

    assert_eq!(place.files(), [""; 0]);
}

#[test]
fn git_gets_fixed_settings_and_nothing_else() {
    let place = Place::new("settings");
    let ada = place.repositories.add("ada");
    let revision = ada.commit(&[("main.keela", "")]);
    let log = place.repositories.0.join("log");

    // The first line of the program put this away, before it set its own.
    place.repositories.set_git(&format!(
        "env | sort | sed \"s/^GIT_ALLOW_PROTOCOL=.*/GIT_ALLOW_PROTOCOL=$allowed/\" >> '{0}'\n\
         echo \"$@\" >> '{0}'\ngit \"$@\"",
        log.display()
    ));

    place.fetch("ada", &revision).unwrap();

    // Another server would send all of its names otherwise.
    place.find("ada", Some("main")).unwrap();

    let log = fs::read_to_string(log).unwrap();

    for wanted in [
        "GIT_ALLOW_PROTOCOL=https:ssh",
        "GIT_TERMINAL_PROMPT=0",
        "GIT_CONFIG_NOSYSTEM=1",
        "GIT_CONFIG_GLOBAL=/dev/null",
        "GIT_SSH_COMMAND=ssh -oBatchMode=yes -oStrictHostKeyChecking=yes",
        "-c credential.helper= ",
        "-c http.followRedirects=false ",
        "--no-recurse-submodules -- https://git.test/ada ",
        "ls-remote --quiet --heads --tags -- https://git.test/ada ",
    ] {
        assert!(log.contains(wanted), "{wanted} is missing in {log}");
    }

    // Cargo sets some of these for every test.

    assert!(!log.contains("CARGO_"), "{log}");
}

#[test]
fn a_git_that_goes_wrong_leaves_nothing_behind() {
    let place = Place::new("wrong");
    let revision = "a".repeat(40);

    let missing =
        Imports::in_folder(place.folder(), place.repositories.0.join("bin/no-git-is-here"));

    let error = missing.begin().unwrap().find("https://git.test/ada", None).unwrap_err();

    assert_eq!(
        error.to_string(),
        "only Git can do that, and there is none here. Install it from https://git-scm.com"
    );

    for (said, help) in [
        (
            "Host key verification failed.\nfatal: Could not read from remote repository.",
            "Connect to it once",
        ),
        ("git@git.test: Permission denied (publickey).", "ssh-add"),
        ("fatal: unable to access 'x': The requested URL returned error: 301", "is elsewhere now"),
        ("fatal: remote error: upload-pack: not our ref aaaa", "no such commit"),
        ("fatal: unable to access 'x': Could not resolve host: git.test", "online"),
        ("fatal: \u{1b}[2J\u{202e}", "online"),
    ] {
        place.repositories.set_git(&format!("cat >&2 <<'END'\n{said}\nEND\nexit 128"));

        let error = place.error("ada", &revision);

        assert!(error.starts_with("Git says: ") && error.contains(help), "{error}");
        assert!(!error.contains(['\u{1b}', '\u{202e}', '\n']), "{error}");
    }

    // More than a repository may have, which the disk would feel.
    place
        .repositories
        .set_git("case \"$*\" in *' fetch '*) head -c 110000000 /dev/zero > big; sleep 60;; esac");

    assert_eq!(
        place.error("ada", &revision),
        "it has more than 100 MB at this commit. Keep the setup in a repository of its own"
    );

    // Somebody ended Keela in the middle, and the next one cleans up.
    fs::create_dir_all(place.folder().join("1.part/work/objects")).unwrap();
    drop(place.imports.begin().unwrap());

    assert_eq!(place.files(), [""; 0]);
}

#[test]
fn two_can_fetch_at_the_same_time() {
    let place = Place::new("together");

    drop(place.imports.begin().unwrap());

    // Another Keela is still at work.
    let other = place.folder().join("1.part");

    fs::create_dir_all(other.join("work")).unwrap();

    let lock = fs::File::create(other.join(".lock")).unwrap();

    lock.lock().unwrap();

    let fetching = place.imports.begin().unwrap();

    assert!(other.join("work").exists(), "nobody takes it away from somebody else");
    assert!(place.imports.change().is_ok(), "Git takes long, and nobody waits for it");

    drop(fetching);

    // Closing it is not enough while another test starts a program, which holds each open file for a moment.
    lock.unlock().unwrap();

    drop(place.imports.begin().unwrap());

    assert_eq!(place.files(), [""; 0]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_server_cannot_fill_the_memory() {
    let place = Place::new("memory");
    let ada = place.repositories.add("ada");
    let revision = ada.commit(&[("main.keela", "")]);

    // What Git calls keeps the limit, too. This reads two gigabytes into one line.
    let log = place.repositories.0.join("log");

    place.repositories.set_git(&format!(
        "ulimit -v > '{}'\nhead -c 2000000000 /dev/zero | sort > /dev/null || exit 1\n\
         echo 'fatal: it had room for all of it' >&2\nexit 1",
        log.display()
    ));

    let error = place.error("ada", &revision);

    assert_eq!(fs::read_to_string(log).unwrap(), "976562\n");
    assert!(!error.contains("room for all"), "{error}");

    place.repositories.set_git(
        "echo 'fatal: Out of memory, malloc failed (tried to allocate 90 bytes)' >&2\nexit 128",
    );

    assert_eq!(
        place.error("ada", &revision),
        "its answers need more than 1000 MB of memory. Keep the setup in a repository of its own"
    );
}

#[test]
fn a_lock_file_is_read_as_if_a_stranger_wrote_it() {
    let place = Place::new("pins");
    let folder = &place.repositories.0;
    let path = folder.join(LOCK_FILE);
    let (one, two) = ("1".repeat(64), "2".repeat(64));
    let mut pins = Pins::read(folder).unwrap();

    assert_eq!(pins.find(top("https://git.test/ada", "b")), None);

    pins.add(top("https://git.test/bob", "a"), &one);
    pins.add(top("https://git.test/ada", "b"), &two);
    pins.add(top("https://git.test/ada", "b"), &one);

    assert_eq!(
        pins.find(top("https://git.test/ada", "b")),
        Some(two.as_str()),
        "the first one stays"
    );

    // A folder is a place of its own, with a checksum of its own.
    let folder_of = |folder| From { folder: Some(folder), ..top("https://git.test/ada", "b") };

    pins.add(folder_of("review"), &one);

    assert_eq!(pins.find(folder_of("review")), Some(one.as_str()));
    assert_eq!(pins.find(folder_of("other")), None);

    let text = pins.text();

    assert_eq!(text.matches("folder").count(), 1, "{text}");
    assert!(text.find("ada") < text.find("bob"), "{text}");

    fs::write(&path, &text).unwrap();

    assert_eq!(Pins::read(folder).unwrap().text(), text);

    let pin = |sum: &str| format!(r#"{{ "git": "a", "revision": "b", "sha256": "{sum}" }}"#);
    let file = |pins: &str| format!(r#"{{ "version": 1, "imports": [{pins}] }}"#);

    for damaged in [
        String::new(),
        "<<<<<<< ours\n".to_owned(),
        file(&pin("../../etc")),
        file(&format!("{}, {}", pin(&one), pin(&two))),
        r#"{ "version": 1, "imports": [], "more": 1 }"#.to_owned(),
    ] {
        fs::write(&path, &damaged).unwrap();

        let error = Pins::read(folder).unwrap_err();

        assert!(error.to_string().ends_with("keela.lock is damaged"), "{error}");

        assert_eq!(
            error.help("keela import fetch team.keela"),
            "Take the version of it that worked last, or remove it and run `keela import fetch team.keela`"
        );
    }

    fs::write(&path, r#"{ "version": 2, "imports": {} }"#).unwrap();

    let error = Pins::read(folder).unwrap_err().to_string();

    assert!(error.ends_with("keela.lock comes from a later Keela"), "{error}");
}

#[test]
fn a_folder_is_all_that_counts_of_a_repository() {
    let place = Place::new("folder");
    let ada = place.repositories.add("ada");

    let revision = ada.commit(&[
        ("setups/My Team/main.keela", "use style\n"),
        ("setups/My Team/style.keela", "// Ours.\n"),
        ("setups/My Team/my-notes.keela", ""),
        ("setups/main.keela", "// Around it.\n"),
        ("main.keela", "// At the top.\n"),
    ]);

    let fetched = place.fetch_folder("ada", &revision, Some("setups/My Team")).unwrap();

    assert_eq!(paths(&fetched), ["main.keela", "style.keela"]);
    assert_eq!(left(&fetched), ["my-notes.keela: no `use` can name it"]);

    // The checksum is about what counts, and about nothing around it.
    let list = format!(
        "{}  main.keela\n{}  style.keela\n",
        checksum(b"use style\n"),
        checksum(b"// Ours.\n")
    );

    assert_eq!(fetched.sha256, checksum(list.as_bytes()));

    // The same files count for this folder alone.
    let here = From { folder: Some("setups/My Team"), ..top(ADDRESS, &revision) };

    place.imports.change().unwrap().keep(here, &fetched).unwrap();

    let kept = |from| place.imports.texts(from, &fetched.sha256).unwrap();

    assert_eq!(kept(here), Kept::Same(fetched.texts.clone()));
    assert_eq!(kept(From { folder: Some("setups"), ..here }), Kept::Missing);
    assert_eq!(kept(top(ADDRESS, &revision)), Kept::Missing);
}

#[test]
fn what_is_no_folder_of_a_commit_is_none() {
    let place = Place::new("no-folder");
    let ada = place.repositories.add("ada");
    let text = ada.blob("pub const a = 1\n");
    let to = ada.blob("real");
    let inner = ada.run(&["mktree"], &format!("100644 blob {text}\tmain.keela\n"));

    let revision = ada.commit_tree(&format!(
        "040000 tree {inner}\treal\n\
         120000 blob {to}\tlink\n\
         160000 commit {}\tmodule\n\
         100644 blob {text}\tmain.keela\n",
        "a".repeat(40)
    ));

    assert!(place.fetch_folder("ada", &revision, Some("real")).is_ok());

    // `real` stands for itself again after a new line, and nobody may ask two questions.
    for wrong in
        ["gone", "Real", "link", "link/main", "module", "main.keela", "x\nreal", "real tree"]
    {
        let error = place.fetch_folder("ada", &revision, Some(wrong)).unwrap_err().to_string();

        assert!(error.starts_with("it has no folder `"), "{wrong:?}: {error}");
        assert!(!error.contains('\n'), "{error:?}");
    }
}

/// A Git whose server gives nothing without the login of Ada, and which has saved this answer.
fn private(place: &Place, saved: &str) -> PathBuf {
    let log = place.repositories.0.join("log");

    place.repositories.set_git(&format!(
        "case \"$*\" in\n\
         *'credential fill')\n  \
           {{ echo ASKED; sed 's/^/ASKED /'; echo \"PROMPT $GIT_TERMINAL_PROMPT\"; }} >> '{0}'\n  \
           {saved}\n  exit;;\n\
         *' fetch '*|*' ls-remote '*)\n  \
           sent=$(\"$real\" config --get http.extraHeader)\n  \
           echo \"SENT $sent\" >> '{0}'\n  echo \"WITH $*\" >> '{0}'\n  \
           if [ \"$sent\" != 'Authorization: Basic YWRhOmh1bnRlcjI=' ]; then\n    \
             echo \"remote: you sent $sent\" >&2\n    \
             echo \"fatal: could not read Username for 'https://git.test': terminal prompts disabled\" >&2\n    \
             exit 128\n  fi;;\n\
         esac\ngit \"$@\"",
        log.display()
    ));

    log
}

#[test]
fn a_private_repository_gets_the_login_that_git_has_saved() {
    let place = Place::new("private");
    let revision = place.repositories.add("ada").commit(&[("main.keela", "")]);
    let log = private(&place, "echo username=ada; echo password=hunter2");

    place.find("ada", None).unwrap();

    let fetched = place.fetch("ada", &revision).unwrap();
    let log = fs::read_to_string(log).unwrap();

    assert_eq!(paths(&fetched), ["main.keela"]);

    // Each of the two asks without it first. Only the helper gets the address, and nobody is asked.

    assert_eq!(log.matches("SENT \n").count(), 2, "{log}");
    assert_eq!(log.matches("SENT Authorization: Basic YWRhOmh1bnRlcjI=\n").count(), 2, "{log}");
    assert_eq!(log.matches("ASKED url=https://git.test/ada\n").count(), 2, "{log}");
    assert_eq!(log.matches("PROMPT 0\n").count(), 2, "{log}");

    // Others on the computer can read the arguments of a program.
    let arguments = log.lines().filter(|line| line.starts_with("WITH ")).collect::<String>();

    assert!(!arguments.contains("hunter2") && !arguments.contains("YWRh"), "{arguments}");
}

#[test]
fn a_public_repository_never_hears_who_asks() {
    let place = Place::new("public");
    let revision = place.repositories.add("ada").commit(&[("main.keela", "")]);
    let called = place.repositories.0.join("called");

    place.repositories.set_git(&format!(
        "case \"$*\" in *credential\\ fill) touch '{}';; esac\ngit \"$@\"",
        called.display()
    ));

    place.fetch("ada", &revision).unwrap();

    assert!(!called.exists());
}

#[test]
fn a_login_that_does_not_work_is_never_shown() {
    let place = Place::new("no-login");
    let revision = place.repositories.add("ada").commit(&[("main.keela", "")]);

    for (saved, why) in [
        ("echo 'fatal: hunter2' >&2; exit 128", "Git has no login saved for it"),
        ("echo username=ada; echo password=", "Git has no login saved for it"),
        (
            "echo username=ada; echo password=hunter3",
            "it does not take the login that Git has saved",
        ),
    ] {
        private(&place, saved);

        let error = place.error("ada", &revision);

        assert!(error.contains(why), "{error}");
        assert!(error.contains("`git ls-remote https://git.test/ada`"), "{error}");
        assert!(!error.contains("hunter"), "{error}");
    }

    // The server knows Ada, and does not let her in.
    for said in
        ["repository 'https://git.test/ada/' not found", "The requested URL returned error: 403"]
    {
        place.repositories.set_git(&format!(
            "case \"$*\" in *'credential fill') echo username=ada; echo password=hunter2; exit;; esac\n\
             if [ -z \"$GIT_CONFIG_COUNT\" ]; then echo 'fatal: Authentication failed' >&2; exit 128; fi\n\
             echo \"fatal: {said}\" >&2\nexit 128"
        ));

        let error = place.find("ada", None).unwrap_err();

        assert!(error.contains("The login that Git has saved may not read it"), "{error}");
    }

    // A server can send back what it got, as it came or as it reads it.
    for sent in ["hunter2", "Basic YWRhOmh1bnRlcjI="] {
        place.repositories.set_git(&format!(
            "case \"$*\" in *'credential fill') echo username=ada; echo password=hunter2; exit;; esac\n\
             if [ -z \"$GIT_CONFIG_COUNT\" ]; then echo 'fatal: Authentication failed' >&2; exit 128; fi\n\
             echo 'fatal: remote error: no {sent} here' >&2\nexit 128"
        ));

        let error = place.find("ada", None).unwrap_err();

        assert!(error.starts_with("Git says: nothing. "), "{error}");
    }

    // It can also name a branch like that.
    place.repositories.set_git(
        "case \"$*\" in *'credential fill') echo username=ada; echo password=hunter2; exit;; esac\n\
         if [ -z \"$GIT_CONFIG_COUNT\" ]; then echo 'fatal: Authentication failed' >&2; exit 128; fi\n\
         printf 'ref: refs/heads/hunter2\\tHEAD\\n%s\\tHEAD\\n' 3f2a91c04d5be86f7a10c2d3e4f5061728394a5b",
    );

    let error = place.find("ada", None).unwrap_err();

    assert!(error.starts_with("Git gave an answer that Keela cannot read"), "{error}");
}
