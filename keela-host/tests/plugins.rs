//! What happens with plugins, good and broken ones.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use keela_host::{Fixtures, Plugin, PluginError, examine};
use keela_target::{Command, Existing, Output, Scope, samples};

/// The plugin of the example.
fn paper(arguments: &[&str]) -> Plugin {
    let arguments = arguments.iter().map(ToString::to_string).collect();

    Plugin::new(env!("CARGO_BIN_EXE_keela-paper"), arguments)
}

fn broken(how: &str) -> Plugin {
    paper(&["--broken", how])
}

#[test]
fn a_plugin_describes_writes_and_exports() {
    let plugin = paper(&[]);
    let description = plugin.describe().unwrap();

    assert_eq!(description.name, "paper");

    let [_, blocks] = samples(&description);
    let proposal = plugin.write(&description, Scope::Project, &blocks).unwrap();
    let outputs = proposal.outputs;
    let paths: Vec<_> = outputs.iter().map(Output::path).collect();

    assert_eq!(paths, [".paper/sample-agent.md", ".paper/settings.json"]);

    assert_eq!(proposal.commands.iter().map(Command::line).collect::<Vec<_>>(), ["paper restart"]);

    // The secret stays a name on the whole way.

    assert!(serde_json::to_string(&outputs).unwrap().contains(r#"{"secret":"SAMPLE_TOKEN"}"#));

    let files = [(".paper/a.md", "Do it."), (".paper/b.txt", "?")];

    let files = files.map(|(path, text)| Existing {
        path: path.into(),
        text: text.into(),
        is_executable: false,
    });

    let export = plugin.export(&description, Scope::Project, files.to_vec()).unwrap();

    assert_eq!(export.blocks[0].name, "a");
    assert_eq!(export.left[0].what, ".paper/b.txt");
}

#[test]
fn a_plugin_refuses_only_what_it_was_asked_about() {
    let plugin = broken("picky");
    let description = plugin.describe().unwrap();
    let [_, whole] = samples(&description);
    let ask = |plugin: &Plugin| plugin.write(&description, Scope::Project, &whole).unwrap_err();

    let PluginError::Refused(parts) = ask(&plugin) else { panic!() };

    let agent = whole.iter().find(|block| block.kind == "agent").unwrap();

    assert_eq!(parts[0].place_in(&whole), Some(agent.place));
    assert_eq!(parts[1].place_in(&whole), Some(agent.field("instructions").unwrap().place));
    assert_eq!(parts[1].why, "they are \u{fffd}[31mwet");

    assert_eq!(
        ask(&broken("confused")).to_string(),
        "it refuses the agent \"nobody\", which is not in the setup"
    );
}

#[test]
fn a_broken_plugin_ends_with_a_reason() {
    for (how, wanted) in [
        ("silent", "it ended without an answer"),
        ("refuses", "it says: the paper is wet"),
        ("loud", "its answer is longer than 16000000 bytes"),
        ("nonsense", "its answer cannot be read: expected value at line 1 column 1"),
        (
            "old",
            "it speaks version 0, and this Keela speaks version 3 of the protocol. Update the plugin. \
             `keela target list` shows which ones come with Keela",
        ),
    ] {
        assert_eq!(broken(how).describe().unwrap_err().to_string(), wanted, "{how}");
    }

    // Each system names the exit code in its own way.
    let crash = broken("crash").describe().unwrap_err().to_string();

    assert!(crash.starts_with("it ended without an answer, with exit "), "{crash}");
    assert!(crash.ends_with(": 1: no \u{fffd}[31mpaper"), "{crash}");

    let missing = Plugin::new("keela-no-such-plugin", Vec::new()).describe();

    assert!(matches!(missing, Err(PluginError::Start(_))));
}

#[test]
fn nobody_waits_longer_than_said() {
    let begin = Instant::now();
    let slow = broken("slow").with_patience(Duration::from_millis(300)).describe();

    assert!(matches!(slow, Err(PluginError::Slow(_))));
    assert!(begin.elapsed() < Duration::from_secs(10));
}

#[test]
fn nothing_is_taken_that_leaves_the_places_of_the_target() {
    let description = paper(&[]).describe().unwrap();
    let [_, blocks] = samples(&description);

    for (how, wanted) in [
        ("escape", "\".paper/../../sample-agent.md\" is in no place of this target"),
        ("elsewhere", "\".bashrc\" is in no place of this target"),
    ] {
        let error = broken(how).write(&description, Scope::Home, &blocks).unwrap_err();

        assert_eq!(error.to_string(), wanted);
    }

    for (how, wanted) in [
        (
            "chains",
            "command 1 for a person has a word with something else than letters, digits, and `-_./:=@,+`, or single blanks and `*` between them, so \
             it could be two commands",
        ),
        ("whispers", "command 1 for a person has something that looks like a secret"),
        (
            "strays",
            "command 1 for a person does not begin with a program that the description names",
        ),
        ("orders", "it leaves commands to a person, and writes nothing"),
    ] {
        let blocks = if how == "orders" { &[] } else { blocks.as_slice() };

        let error = broken(how).write(&description, Scope::Home, blocks).unwrap_err();

        assert_eq!(error.to_string(), wanted);
    }

    let error = broken("unknown").write(&description, Scope::Home, &blocks).unwrap_err();

    assert!(error.to_string().contains("unknown field `mode`"), "{error}");
}

fn failures(plugin: &Plugin) -> Vec<(&'static str, String)> {
    failures_with(plugin, None)
}

fn failures_with(plugin: &Plugin, fixtures: Option<&Fixtures>) -> Vec<(&'static str, String)> {
    let requirements = examine(plugin, fixtures).unwrap();

    assert!(requirements.len() >= 4);

    // While coverage is measured, every program leaves such a file where it runs.
    let is_ours = |failure: &String| !failure.starts_with("it wrote `default_");
    let failed = requirements.into_iter().filter_map(|one| Some((one.name, one.failure?)));

    failed.filter(|(_, failure)| is_ours(failure)).collect()
}

#[test]
fn the_example_meets_every_requirement() {
    assert_eq!(failures(&paper(&[])), []);
    assert_eq!(failures(&broken("travels")), []);
}

#[test]
fn each_broken_rule_is_named() {
    for (how, wanted) in [
        ("writes", "It writes no file itself"),
        ("random", "It writes the same for the same setup"),
        ("elsewhere", "It writes a setup that uses all it has"),
        ("old", "It describes its target"),
        ("echo", "It refuses a version of the protocol that it does not know"),
        ("constant", "Everything it says it has changes something"),
        ("chains", "It writes a setup that uses all it has"),
        ("whispers", "It writes a setup that uses all it has"),
        ("orders", "It writes a setup that uses all it has"),
        ("strays", "It writes a setup that uses all it has"),
        ("imagines", "What it names in its description is in what it writes"),
        ("boasts", "What it names in its description is in what it writes"),
        ("roams", "Everything it says it has changes something"),
        ("hurries", "It reads what its program says, and when a step failed"),
    ] {
        let failures = failures(&broken(how));

        assert!(failures.iter().any(|(name, _)| *name == wanted), "{how}: {failures:?}");
    }
}

/// A folder with fixtures that goes away again.
struct Setups(PathBuf);

impl Setups {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let folder = format!("keela-fixtures-{name}-{}", std::process::id());
        let setups = Self(std::env::temp_dir().join(folder));

        let _ = fs::remove_dir_all(&setups.0);

        fs::create_dir_all(&setups.0).unwrap();

        for (path, text) in files {
            let path = setups.0.join(path);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        setups
    }

    fn open(&self) -> Result<Fixtures, String> {
        Fixtures::open(&self.0, false)
    }
}

impl Drop for Setups {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const WRITER: (&str, &str) = ("one/project/.paper/writer.md", "Writes.\n\nBe kind.\n");

#[test]
fn fixtures_are_exported_written_applied_and_removed() {
    let setups = Setups::new(
        "sound",
        &[
            WRITER,
            ("one/project/.paper/settings.json", "{ \"mine\": 1 }\n"),
            ("two/home/.paper/helper.md", "Helps.\n\nBe quick.\n"),
            ("README.md", "Not a fixture."),
        ],
    );

    // Without a stored answer, nobody can say that it is the right one.

    assert_eq!(
        failures_with(&paper(&[]), Some(&setups.open().unwrap())),
        [(
            "It gives the answers that are stored with a fixture",
            "one: it has no `export.json` to compare with. Store the answer with `--record`, and read it"
                .to_owned()
        )]
    );

    assert!(!setups.0.join("one/export.json").exists());

    // What is recorded is what the next run compares with.
    let recording = Fixtures::open(&setups.0, true).unwrap();

    assert_eq!(failures_with(&paper(&[]), Some(&recording)), []);
    assert_eq!(failures_with(&paper(&[]), Some(&setups.open().unwrap())), []);

    let stored = setups.0.join("one/export.json");
    let text = fs::read_to_string(&stored).unwrap();

    fs::write(&stored, text.replace("Be kind.", "Be fast.")).unwrap();

    let failures = failures_with(&paper(&[]), Some(&setups.open().unwrap()));
    let [(name, why)] = failures.as_slice() else { panic!("{failures:?}") };

    assert_eq!(*name, "It gives the answers that are stored with a fixture");
    assert!(why.starts_with("one: it answers something else than `export.json`: line "), "{why}");
    assert!(why.contains(r#"is "text": "Be kind."#), "{why}");
}

#[test]
fn each_broken_rule_about_fixtures_is_named() {
    let shared = ("one/project/.paper/settings.json", "{ \"mine\": 1 }\n");
    let setups = Setups::new("broken", &[WRITER, shared]);
    let fixtures = setups.open().unwrap();

    for (how, wanted, why) in [
        (
            "grows",
            "It writes every fixture so that an export says the same again",
            "one: the setup says something else once it was written and exported again. The agent `writer` differs",
        ),
        (
            "chokes",
            "It can be applied beside every fixture, and removed without a trace",
            "one: it says: too much",
        ),
        (
            "clobbers",
            "It can be applied beside every fixture, and removed without a trace",
            "one: it writes .paper/settings.json as a whole, which is there already and has other things in \
             it. Change only an entry, or use another file",
        ),
        (
            "mute",
            "It exports every fixture",
            "one: it has files, and the plugin says nothing about them, not even in `left`",
        ),
        ("refuses", "It describes its target", "it says: the paper is wet"),
    ] {
        let failures = failures_with(&broken(how), Some(&fixtures));

        assert!(failures.contains(&(wanted, why.to_owned())), "{how}: {failures:?}");
    }

    let empty = Setups::new("unread", &[("one/project/other.txt", "")]);
    let failures = failures_with(&paper(&[]), Some(&empty.open().unwrap()));

    assert_eq!(
        failures,
        [(
            "It exports every fixture",
            "one: `project` has no file that the target says it reads".to_owned()
        )]
    );
}

#[test]
fn a_folder_without_fixtures_is_refused() {
    let empty = Setups::new("none", &[]);
    let shown = empty.0.display().to_string();

    assert_eq!(
        empty.open().unwrap_err(),
        format!(
            "{shown} has no fixtures. Give each one a folder of its own, and in there a folder `project` or \
             `home` with the files of a setup"
        )
    );

    let odd = Setups::new("odd", &[("one/files/a", "")]);
    let shown = odd.0.display().to_string();

    assert_eq!(
        odd.open().unwrap_err(),
        format!(
            "the fixture `one` in {shown} needs either a folder `project` or a folder `home`, with the files \
             that are there"
        )
    );

    assert!(
        Fixtures::open(&odd.0.join("nowhere"), false)
            .unwrap_err()
            .starts_with("cannot open the fixtures in ")
    );
}
