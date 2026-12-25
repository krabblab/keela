//! Where a program comes from, and what Keela refuses to download.

use keela_target::{Answer, Answered, Description, is_version};
use serde_json::{Value, from_str, from_value, json, to_value};

const PAGE: &str = include_str!("../../keela-handbook/plugins.md");
const KEY: &str = "sk-abc123def456ghi789jkl012";

const HOSTS: &str = "its program needs 1 to 5 hosts to come from, each once, by a plain name such as `releases.paper.example`";
const COMMANDS: &str = "it needs 1 to 5 commands, each once, with a plain name that is no shell and has no `.exe`, and the path of a file inside of what is unpacked";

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
        "https://releases.paper.example/{version}/../a",
        "https://releases.paper.example/{version}/%2e%2e/a",
        "https://releases.paper.example/{version}//a",
        "https://releases.paper.example/{version}/a?key=b",
        "https://releases.paper.example/{version}/a#b",
        "https://releases.paper.example/{version}/a b",
        "https://releases.paper.example/{version}/{system}",
        "file:///{version}/a",
        "releases.paper.example/{version}/a",
    ] {
        let sums = mistakes_with(|install| install["checksums"] = json!(address));
        let file = mistakes_with(|install| install["builds"][0]["at"] = json!(address));

        assert_eq!(sums, [checksums], "{address}");
        assert_eq!(file, [build], "{address}");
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

    for words in [json!([]), json!(["a;b"]), json!(["a b"]), json!([KEY]), json!(vec!["a"; 21])] {
        assert_eq!(
            mistakes_with(|install| install["version"] = words.clone()),
            ["it needs 1 to 20 plain words that make its program say its version"],
            "{words}"
        );
    }
}

#[test]
fn a_version_is_three_numbers_and_belongs_to_keela() {
    for version in ["0.1.0", "10.20.30", "1.4.0-rc.1", "2.0.0-beta"] {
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
