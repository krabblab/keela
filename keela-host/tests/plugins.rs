//! What happens with plugins, good and broken ones.

use std::time::{Duration, Instant};

use keela_host::{Plugin, PluginError, examine};
use keela_target::{Existing, Output, Scope, samples};

/// The plugin of the example, which Cargo builds before the tests.
fn paper(arguments: &[&str]) -> Plugin {
    let mut folder = std::env::current_exe().unwrap();

    // From `target/debug/deps/plugins-...` to `target/debug/examples`.
    folder.pop();
    folder.pop();

    let program = folder.join("examples").join(format!("paper{}", std::env::consts::EXE_SUFFIX));

    Plugin::new(program, arguments.iter().map(ToString::to_string).collect())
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
    let outputs = plugin.write(&description, Scope::Project, &blocks).unwrap();
    let paths: Vec<_> = outputs.iter().map(Output::path).collect();

    assert_eq!(paths, [".paper/sample-agent.md", ".paper/settings.json"]);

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
fn a_broken_plugin_ends_with_a_reason() {
    for (how, wanted) in [
        ("silent", "it ended without an answer"),
        ("refuses", "it says: the paper is wet"),
        ("loud", "its answer is longer than 16000000 bytes"),
        ("nonsense", "its answer cannot be read: expected value at line 1 column 1"),
        (
            "old",
            "it speaks version 0, and this Keela speaks version 1 of the protocol. Update the plugin",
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

    let error = broken("unknown").write(&description, Scope::Home, &blocks).unwrap_err();

    assert!(error.to_string().contains("unknown field `mode`"), "{error}");
}

fn failures(plugin: &Plugin) -> Vec<(&'static str, String)> {
    let requirements = examine(plugin).unwrap();

    assert!(requirements.len() >= 4);

    requirements.into_iter().filter_map(|one| Some((one.name, one.failure?))).collect()
}

#[test]
fn the_example_meets_every_requirement() {
    assert_eq!(failures(&paper(&[])), []);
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
    ] {
        let failures = failures(&broken(how));

        assert!(failures.iter().any(|(name, _)| *name == wanted), "{how}: {failures:?}");
    }
}
