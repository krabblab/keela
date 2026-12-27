//! Where a program comes from, and what Keela refuses to download.

use std::cmp::Ordering;

use keela_target::{
    Answer, Answered, Block, Description, Install, abilities, compare, is_version, verify_for,
    version_in,
};

use serde_json::{Value, from_str, from_value, json, to_value};

const PAGE: &str = include_str!("../../keela-handbook/plugins.md");
const KEY: &str = "sk-abc123def456ghi789jkl012";

const HOSTS: &str = "its program needs 1 to 5 hosts to come from, each once, by a plain name such as `releases.paper.example`";
const COMMANDS: &str = "it needs 1 to 5 commands, each once, with a plain name that is no shell and not of Keela, and the path of a file inside of what is unpacked, both without an ending such as `.exe`";

/// The description that the handbook shows.
fn whole() -> Value {
    let example = PAGE.split("```json answer\n").nth(1).unwrap().split_once("```").unwrap().0;
    let answered: Answered = from_str(example).unwrap();

    match answered.answer {
        Answer::Description(description) => to_value(description).unwrap(),
        other => panic!("{other:?}"),
    }
}

/// What is wrong once something in `install` is another one.
fn mistakes_with(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let mut changed = whole();

    change(&mut changed["install"]);

    from_value::<Description>(changed).unwrap().mistakes()
}

#[test]
fn each_way_to_publish_a_program_can_be_said() {
    assert_eq!(mistakes_with(|_| ()), [""; 0]);

    // One file that is the program itself, with its checksum in JSON.
    let single = mistakes_with(|install| {
        install["checksums"] = json!("https://releases.paper.example/{version}/manifest.json");
        install["commands"] = json!([{ "name": "paper", "file": "paper" }]);

        install["builds"] = json!([{
            "system": "linux_musl",
            "processor": "aarch64",
            "at": "https://releases.paper.example/{version}/linux-arm64-musl/paper",
            "sha256": { "json": ["platforms", "linux-arm64-musl", "checksum"] }
        }]);
    });

    assert_eq!(single, [""; 0]);

    // Releases on a page that leads to the newest one, with files on another host.
    let page = mistakes_with(|install| {
        install["hosts"] = json!(["code.example", "files.code.example"]);
        install["checksums"] = json!("https://code.example/paper/v{version}/SHA256SUMS");

        install["latest"] = json!({
            "at": "https://code.example/paper/releases/latest", "read": "redirect", "after": "v"
        });

        install["builds"] = json!([{
            "system": "macos",
            "processor": "aarch64",
            "at": "https://code.example/paper/v{version}/paper-v{version}-macos.tar.gz",
            "sha256": "listed",
            "packed": { "as": "tar_gz", "folder": "paper-v{version}-macos" }
        }]);
    });

    assert_eq!(page, [""; 0]);

    let json = mistakes_with(|install| {
        install["latest"]["read"] = json!({ "json": ["tag_name"] });
        install["latest"]["after"] = json!("paper-v");
    });

    assert_eq!(json, [""; 0]);
}

#[test]
fn a_program_comes_only_from_hosts_that_somebody_can_read() {
    for hosts in [
        json!([]),
        json!(["releases.paper.example", "releases.paper.example"]),
        json!(["releases.paper.example", "a.b", "b.b", "c.b", "d.b", "e.b"]),
        json!(["releases.paper.example", "localhost"]),
        json!(["releases.paper.example", "127.0.0.1"]),
        json!(["releases.paper.example", "[::1]"]),
        json!(["releases.paper.example", "other.example:8443"]),
        json!(["releases.paper.example", "ada@other.example"]),
        json!(["releases.paper.example", "Other.example"]),
        json!(["releases.paper.example", "p\u{430}per.example"]),
        json!(["releases.paper.example", "*.example"]),
        json!(["releases.paper.example", "other..example"]),
        json!(["releases.paper.example", "-other.example"]),
    ] {
        let found = mistakes_with(|install| install["hosts"] = hosts.clone());

        assert!(found.iter().any(|one| one == HOSTS), "{hosts} {found:?}");
    }
}

#[test]
fn an_address_is_one_of_a_named_host() {
    let checksums = "the checksums need an address that begins with `https://` and one of the hosts, with `{version}` in it";

    let latest = "the newest version needs an address that begins with `https://` and one of the hosts, without a version";
    let build = "the build for Linux on x86-64 needs an address that begins with `https://` and one of the hosts, with `{version}` in it";

    for address in [
        "http://releases.paper.example/{version}/a",
        "https://other.example/{version}/a",
        "https://releases.paper.example.other.example/{version}/a",
        "https://releases.paper.example@other.example/{version}/a",
        "https://releases.paper.example:8443/{version}/a",
        "https://{version}.paper.example/a",
        "file:///{version}/a",
        "releases.paper.example/{version}/a",
    ] {
        let sums = mistakes_with(|install| install["checksums"] = json!(address));
        let file = mistakes_with(|install| install["builds"][0]["at"] = json!(address));

        assert_eq!(sums, [checksums], "{address}");
        assert_eq!(file, [build], "{address}");
    }

    let path = "each address has at most 300 characters, and in each part of its path only letters, digits, and `-_.+`, without a dot at the beginning and without something like a secret";

    for rest in
        ["../a", "%2e%2e/a", "/a", "a?key=b", "a#b", "a b", "{system}", KEY, &"a".repeat(300)]
    {
        let address = json!(format!("https://releases.paper.example/{{version}}/{rest}"));
        let sums = mistakes_with(|install| install["checksums"] = address.clone());
        let file = mistakes_with(|install| install["builds"][0]["at"] = address);

        assert_eq!((sums, file), (vec![path.to_owned()], vec![path.to_owned()]), "{rest}");
    }

    // Another version could stand behind an address without one.
    let whole = "https://releases.paper.example/a";

    assert_eq!(mistakes_with(|install| install["checksums"] = json!(whole)), [checksums]);
    assert_eq!(mistakes_with(|install| install["builds"][0]["at"] = json!(whole)), [build]);

    let found = mistakes_with(|install| {
        install["latest"]["at"] = json!("https://releases.paper.example/{version}/latest");
    });

    assert_eq!(found, [latest]);
}

#[test]
fn people_see_whose_files_they_get() {
    let mut install: Install = from_value(whole()["install"].clone()).unwrap();

    assert_eq!(Vec::from_iter(install.sources()), ["https://releases.paper.example/"]);
    assert_eq!(install.others().count(), 0);

    install.hosts = vec!["code.example".to_owned(), "files.code.example".to_owned()];
    install.latest.at = "https://code.example/ada/paper/releases/latest".to_owned();
    install.checksums = "https://code.example/ada/paper/releases/get/v{version}/sums".to_owned();

    for build in &mut install.builds {
        build.at = "https://code.example/eve/paper-{version}/paper".to_owned();
    }

    assert_eq!(
        Vec::from_iter(install.sources()),
        ["https://code.example/ada/paper/releases/", "https://code.example/eve/"]
    );

    assert_eq!(Vec::from_iter(install.others()), ["files.code.example"]);
}

#[test]
fn a_build_stays_in_its_folder_and_is_there_once() {
    for folder in ["..", "/paper", "a/../..", "a/", "", "c:/paper", "a\\b"] {
        assert_eq!(
            mistakes_with(|install| install["builds"][0]["packed"]["folder"] = json!(folder)),
            ["the build for Linux on x86-64 has a folder that is no path inside of its archive"],
            "{folder}"
        );
    }

    let twice = mistakes_with(|install| {
        let one = install["builds"][0].clone();

        install["builds"].as_array_mut().unwrap().push(one);
    });

    assert_eq!(twice, ["the build for Linux on x86-64 is there twice"]);

    assert_eq!(
        mistakes_with(|install| install["builds"] = json!([])),
        ["its program has 0 builds, and it needs 1 to 8"]
    );

    let same = mistakes_with(|install| {
        install["builds"][0]["at"] = json!("https://releases.paper.example/{version}/linux/paper");
        install["builds"][1]["at"] =
            json!("https://releases.paper.example/{version}/windows/paper");
    });

    assert_eq!(
        same,
        [
            "the build for Windows on x86-64 has the same name as another file, so nobody can say which checksum is its own"
        ]
    );

    let single = mistakes_with(|install| {
        install["builds"][1].as_object_mut().unwrap().remove("packed");
    });

    assert_eq!(
        single,
        [
            "the build for Windows on x86-64 is no archive, so it can only have one command, whose file is its name"
        ]
    );

    let ways = [json!([]), json!([""]), json!([KEY]), json!(vec!["a"; 11])];

    for names in ways {
        let sum = json!({ "json": names });

        assert_eq!(
            mistakes_with(|install| install["builds"][1]["sha256"] = sum.clone()),
            ["the build for Windows on x86-64 needs 1 to 10 short names that lead to its checksum"],
            "{sum}"
        );

        assert_eq!(
            mistakes_with(|install| install["latest"]["read"] = sum.clone()),
            [
                "the newest version needs 1 to 10 short names that lead to it, and a plain text before it"
            ],
            "{sum}"
        );
    }
}

#[test]
fn a_command_is_a_plain_program_that_is_unpacked() {
    let own = json!({ "name": "paper", "file": "bin/paper" });

    for command in [
        json!({ "name": "bash", "file": "bin/paper" }),
        json!({ "name": "sudo", "file": "bin/paper" }),
        json!({ "name": "../paper", "file": "bin/paper" }),
        json!({ "name": "Paper", "file": "bin/paper" }),
        json!({ "name": "scissors.exe", "file": "bin/scissors" }),
        json!({ "name": "scissors.cmd", "file": "bin/scissors" }),
        json!({ "name": "scissors", "file": "bin/scissors.exe" }),
        json!({ "name": "nul", "file": "bin/scissors" }),
        json!({ "name": "keela", "file": "bin/scissors" }),
        json!({ "name": "Keela-runtime", "file": "bin/scissors" }),
        json!({ "name": "scissors", "file": "../scissors" }),
        json!({ "name": "scissors", "file": "/bin/scissors" }),
        json!({ "name": "scissors", "file": "" }),
        json!({ "name": KEY, "file": "bin/scissors" }),
    ] {
        assert_eq!(
            mistakes_with(|install| install["commands"] = json!([own, command])),
            [COMMANDS],
            "{command}"
        );
    }

    assert_eq!(
        mistakes_with(|install| install["program"] = json!("scissors")),
        ["the program that it installs is none of its commands"]
    );

    for words in [
        json!([]),
        json!(["a;b"]),
        json!(["a b"]),
        json!([KEY]),
        json!(["--token"]),
        json!(vec!["a"; 20]),
        json!(["a".repeat(200)]),
    ] {
        assert_eq!(
            mistakes_with(|install| install["version"] = words.clone()),
            [
                "it needs 1 to 19 plain words that make its program say its version, with at most 200 characters"
            ],
            "{words}"
        );
    }
}

#[test]
fn a_version_is_three_numbers_and_belongs_to_keela() {
    for version in
        ["0.1.0", "10.20.30", "1.4.0-rc.1", "2.0.0-beta", "24.0.0-v8-canary20250101abcdef"]
    {
        assert!(is_version(version), "{version}");
    }

    for version in [
        "",
        "1",
        "1.4",
        "1.4.0.0",
        "v1.4.0",
        "01.4.0",
        "1.4.0-",
        "1.4.0-rc..1",
        "1.4.0+a",
        "latest",
        "1.4.x",
        " 1.4.0",
        "1.4.0\n",
        "1..0",
        "1.4.0/..",
        "9999999999.0.0",
    ] {
        assert!(!is_version(version), "{version:?}");
    }

    assert_eq!(
        mistakes_with(|install| install["oldest"] = json!("1.4")),
        ["the oldest version of its program needs three numbers, as in `1.4.0`"]
    );

    let mut taken = whole();

    taken["options"] =
        json!([{ "of": "setup", "name": "version", "takes": "text", "note": "Which one" }]);

    assert_eq!(
        from_value::<Description>(taken.clone()).unwrap().mistakes(),
        [
            "a setup says with `version` which one of its program it wants, so no option can have that name"
        ]
    );

    // A plugin that installs nothing can still have such an option.
    taken["install"] = Value::Null;

    assert_eq!(from_value::<Description>(taken).unwrap().mistakes(), [""; 0]);
}

fn setup(version: &str) -> Block {
    let version = json!({ "name": "version", "value": { "text": version } });

    let own =
        json!({ "name": "paper", "value": { "block": { "kind": "paper", "fields": [version] } } });

    from_value(json!({ "kind": "setup", "name": "machine", "fields": [own] })).unwrap()
}

#[test]
fn a_setup_says_with_version_which_one_it_wants() {
    let target: Description = from_value(whole()).unwrap();
    let option = target.options_of("setup").find(|option| option.name == "version");

    assert!(option.is_some(), "it means the same for each target");
    assert_eq!(target.options_of("agent").filter(|option| option.name == "version").count(), 0);

    for version in ["latest", "1.4.0"] {
        let setup = [setup(version)];

        assert!(verify_for(&setup, &target, None).mistakes.is_empty());
        assert_eq!(target.version_for(&setup), Ok(Some(version)));
        assert_eq!(abilities(&setup, &target), [], "it has a question of its own");
    }

    let found = &verify_for(&[setup("1.4")], &target, None).mistakes[0];

    assert_eq!(found.message, "`version` cannot be \"1.4\"");
    assert_eq!(found.help, "Write all three numbers, as in \"1.4.0\", or \"latest\"");

    assert_eq!(target.version_for(&[]), Ok(None));

    assert_eq!(
        target.version_for(&[setup("1.4.0"), setup("latest")]).unwrap_err(),
        "one setup wants Paper 1.4.0, and another one latest. There is only one on a computer, so write the same version"
    );

    let without: Description = from_value({
        let mut whole = whole();

        whole.as_object_mut().unwrap().remove("install");
        whole
    })
    .unwrap();

    assert_eq!(without.options_of("setup").filter(|option| option.name == "version").count(), 0);
}

#[test]
fn versions_have_an_order_and_are_found_in_what_a_program_says() {
    assert_eq!(compare("1.10.0", "1.9.9"), Ordering::Greater);
    assert_eq!(compare("1.4.0-rc.1", "1.4.0"), Ordering::Less);
    assert_eq!(compare("1.4.0", "1.4.0"), Ordering::Equal);

    for said in ["paper 1.4.0", "1.4.0 (Paper)\n", "Paper v1.4.0, of 2026", "paper-cli\n1.4.0;"] {
        assert_eq!(version_in(said), Some("1.4.0"), "{said}");
    }

    assert_eq!(version_in("paper 1.4"), None);
}

#[test]
fn a_program_that_takes_a_file_updates_itself() {
    let without = mistakes_with(|install| drop(install.as_object_mut().unwrap().remove("updates")));

    assert_eq!(
        without,
        ["a program that takes a file has to change its version itself, so it needs `updates`"]
    );

    for words in [json!([""]), json!(["update\n"]), json!(["--token", KEY])] {
        assert_eq!(
            mistakes_with(|install| install["updates"] = words.clone()),
            [
                "it needs 1 to 19 plain words that make its program go to another version, with at most 200 characters"
            ],
            "{words}"
        );
    }

    let any = |folder: &str| {
        mistakes_with(|install| install["builds"][0]["packed"]["folder"] = json!(folder))
    };

    assert_eq!(any("*"), [""; 0]);
    assert_eq!(any("paper-*").len(), 1);
}

#[test]
fn the_program_that_takes_the_file_is_the_one_that_is_installed() {
    let other = mistakes_with(|install| {
        install["program"] = json!("paperd");
        install["commands"] = json!([{ "name": "paper", "file": "bin/paper" }, { "name": "paperd", "file": "bin/paperd" }]);
    });

    assert_eq!(
        other,
        ["the program that it installs is another one than the one that takes its file"]
    );
}

#[test]
fn a_script_says_which_node_it_needs_and_nothing_else() {
    let with = |needs: Value| {
        let mut changed = whole();

        changed["install"]["needs"] = needs;
        changed.as_object_mut().unwrap().remove("takes");
        from_value::<Description>(changed)
    };

    assert_eq!(with(json!({ "node": "20.0.0" })).unwrap().mistakes(), [""; 0]);

    assert_eq!(
        with(json!({ "node": "20" })).unwrap().mistakes(),
        ["the oldest Node.js for its program needs three numbers, as in `20.0.0`"]
    );

    // Whoever could name any program here could run anything.

    assert!(with(json!({ "python": "3.12.0" })).is_err());
    assert!(with(json!({ "node": "20.0.0", "words": ["--eval"] })).is_err());

    assert_eq!(
        mistakes_with(|install| install["needs"] = json!({ "node": "20.0.0" })),
        ["a program that takes a file cannot need Node.js"]
    );
}
