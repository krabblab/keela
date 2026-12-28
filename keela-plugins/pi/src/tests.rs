//! What the plugin answers for each fixture, and what it refuses.

use std::path::Path;

use keela_host::gather;

use keela_target::values::{block, field, list, part, text};

use keela_target::{
    Answer, Answered, Block, Existing, Export, Field, PROTOCOL, Proposal, Scope, Target, Value,
    hide, misplaced, samples, serve,
};

use serde_json::json;

use crate::Pi;
use crate::describe::{NAME, description};

fn fixture(name: &str, file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name).join(file);

    std::fs::read_to_string(path).unwrap()
}

fn files(name: &str, scope: Scope) -> Vec<Existing> {
    let place = if scope == Scope::Home { "home" } else { "project" };

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name).join(place);

    gather(&folder, &description(), scope).unwrap().files
}

#[test]
fn every_fixture_gives_its_stored_answers() {
    for (name, scope) in [
        ("team", Scope::Project),
        ("minimal", Scope::Project),
        ("broken", Scope::Project),
        ("person", Scope::Home),
    ] {
        let export = Pi.export(scope, &files(name, scope)).unwrap();
        let stored: Export = serde_json::from_str(&fixture(name, "export.json")).unwrap();

        assert_eq!(export, stored, "{name}");
        assert_eq!(description().mistakes_in_export(&export), Vec::<String>::new());

        let mut blocks = export.blocks;

        hide(&mut blocks, NAME);

        let proposal = Pi.write(scope, &blocks).unwrap();
        let stored: Proposal = serde_json::from_str(&fixture(name, "write.json")).unwrap();

        assert_eq!(proposal, stored, "{name}");
    }
}

#[test]
fn everything_together_is_written_in_both_places() {
    for (scope, place) in [(Scope::Project, "AGENTS.md"), (Scope::Home, ".pi/agent/mcp.json")] {
        let [_, whole] = samples(&description().in_scope(scope));
        let outputs = Pi.write(scope, &whole).unwrap().outputs;

        assert!(outputs.iter().any(|output| output.path() == place));
        assert_eq!(description().mistakes_in(scope, &outputs), Vec::<String>::new());
    }
}

/// Asks as Keela does.
#[test]
fn a_question_gets_an_answer() {
    let question = serde_json::to_vec(&json!({ "protocol": PROTOCOL, "ask": "describe" })).unwrap();

    let mut answer = Vec::new();

    serve(&Pi, question.as_slice(), &mut answer).unwrap();

    let answered: Answered = serde_json::from_slice(&answer).unwrap();

    assert_eq!(answered.answer, Answer::Description(description().into()));
}

/// The blocks of a setup with some fields for Pi.
fn setup(fields: Vec<Field>) -> Block {
    block("setup", "a", part(NAME, fields).into_iter().collect())
}

fn server(name: &str, own: Vec<Field>) -> Block {
    let run = field("run", list(["a".to_owned()]));

    block("mcp", name, [vec![run], part(NAME, own).into_iter().collect()].concat())
}

fn words(name: &str, all: &[&str]) -> Field {
    field(name, list(all.iter().map(|word| (*word).to_owned())))
}

fn refused(scope: Scope, blocks: &[Block]) -> String {
    Pi.write(scope, blocks).unwrap_err().to_string()
}

#[test]
fn a_model_needs_its_provider() {
    for (model, is_good) in
        [("anthropic/x", true), ("openrouter/anthropic/x", true), ("x", false), ("/x", false)]
    {
        let setup = block("setup", "a", vec![field("model", text(model))]);

        assert_eq!(Pi.write(Scope::Project, &[setup]).is_ok(), is_good, "{model}");
    }
}

#[test]
fn a_project_can_give_tools_and_take_them_away() {
    let tools = |all: &[&str]| [setup(vec![words("tools", all)])];

    for scope in [Scope::Project, Scope::Home] {
        assert!(Pi.write(scope, &tools(&["-bash", "-write"])).is_ok());
        assert!(Pi.write(scope, &tools(&["read", "+codemode"])).is_ok());
    }

    // With a wrong name, nothing would go away.

    assert!(refused(Scope::Home, &tools(&["-Bash"])).contains("nothing would go away"));
}

/// Pi puts the list of a project behind the one of a person, and an empty one would not count any more.
#[test]
fn no_tools_at_home_stay_none_in_every_project() {
    let outputs = Pi.write(Scope::Home, &[setup(vec![words("tools", &[])])]).unwrap();
    let written = serde_json::to_string(&outputs).unwrap();

    for tool in ["-read", "-bash", "-edit", "-write"] {
        assert!(written.contains(tool), "{written}");
    }
}

/// Keela writes an empty list as one that takes each tool away, so this one could not come back as it was.
#[test]
fn an_empty_list_of_tools_is_left_with_what_to_do() {
    let left = exported(".pi/settings.json", "{ \"defaultTools\": [] }").left;

    assert!(left[0].why.contains("Give the setup `tools = []`"), "{left:?}");
}

#[test]
fn a_server_or_a_skill_that_pi_would_leave_out_is_refused() {
    let server = server("a", vec![field("timeout", Value::Int(0))]);

    assert!(refused(Scope::Home, &[server]).contains("0 seconds"));

    let files = Value::Map(vec![(".gitignore".to_owned(), text("*"))]);
    let skill = block("skill", "a", vec![field("description", text("a")), field("files", files)]);

    assert!(refused(Scope::Home, &[skill]).contains("Pi skips"));
}

fn exported(path: &str, text: &str) -> Export {
    let file = Existing { path: path.to_owned(), text: text.to_owned(), is_executable: false };

    Pi.export(Scope::Project, &[file]).unwrap()
}

/// Without the part that is wrong, a setup would start a server that Pi leaves out.
#[test]
fn a_server_that_pi_refuses_stays_out_of_an_export() {
    for odd in [
        r#""timeout": -5"#,
        r#""timeout": 0"#,
        r#""timeout": "30""#,
        r#""description": 5"#,
        r#""enabled": null"#,
        r#""toolExposure": null"#,
    ] {
        let text = format!(r#"{{"mcpServers": {{"a": {{"command": "a", {odd}}}}}}}"#);
        let export = exported(".pi/mcp.json", &text);

        assert!(export.blocks.is_empty(), "{odd}");
        assert_eq!(export.left.len(), 1, "{odd}");
    }
}

#[test]
fn an_export_names_every_null() {
    for text in [
        r#"{"mcpServers": null}"#,
        r#"{"mcpServers": {"a": null}}"#,
        r#"{"autoEnableCodemode": null}"#,
    ] {
        assert_eq!(exported(".pi/mcp.json", text).left.len(), 1, "{text}");
    }
}

#[test]
fn an_export_has_none_of_two_servers_that_pi_takes_for_one() {
    let text = r#"{"mcpServers": {"my_notes": {"command": "a"}, "my-notes": {"command": "b"}}}"#;

    let export = exported(".pi/mcp.json", text);

    assert!(export.blocks.is_empty());
    assert_eq!(export.left.len(), 2);
    assert!(export.left[0].why.contains("for one server"));
}

#[test]
fn every_name_of_a_file_with_instructions_counts() {
    for name in ["AGENTS.MD", "CLAUDE.md", "CLAUDE.MD"] {
        assert_eq!(exported(name, "Hello.").blocks.len(), 1, "{name}");
    }
}

/// Some disks take small and large letters for one, and then each file comes with both names.
#[test]
fn one_file_with_two_names_is_named_once() {
    let left = |files: &[(&str, &str)]| {
        let file = |(path, text): &(&str, &str)| Existing {
            path: (*path).to_owned(),
            text: (*text).to_owned(),
            is_executable: false,
        };

        let files: Vec<_> = files.iter().map(file).collect();
        let left = Pi.export(Scope::Project, &files).unwrap().left;

        left.into_iter().map(|left| left.what).collect::<Vec<_>>()
    };

    let first = ("AGENTS.override.md", "a");

    assert_eq!(left(&[first, ("AGENTS.md", "b"), ("AGENTS.MD", "b")]), ["AGENTS.md"]);
    assert_eq!(left(&[first, ("AGENTS.md", "b"), ("AGENTS.MD", "c")]), ["AGENTS.md", "AGENTS.MD"]);
    assert_eq!(left(&[("CLAUDE.md", "b"), ("CLAUDE.MD", "b")]), [""; 0]);
}

#[test]
fn only_what_pi_does_not_read_in_a_project_is_refused_there() {
    for (name, value, is_read) in [
        ("project_trust", "always", false),
        ("cache_warming", "off", false),
        ("share_destination", "gist", true),
        ("session_folder", "a", true),
        ("block_images", "off", true),
        ("extra_usage_warning", "off", true),
        ("analytics", "on", true),
    ] {
        let setup = [setup(vec![field(name, text(value))])];

        let found = |scope| misplaced(&setup, &description(), scope);

        assert_eq!(found(Scope::Project).is_empty(), is_read, "{name}");
        assert_eq!(found(Scope::Home), [], "{name}");
        assert!(Pi.write(Scope::Home, &setup).is_ok(), "{name}");
    }
}

#[test]
fn two_servers_that_pi_takes_for_one_are_refused() {
    let servers = [server("my-notes", Vec::new()), server("my_notes", Vec::new())];

    assert!(refused(Scope::Home, &servers).contains("takes the servers `my-notes` and `my_notes`"));
    assert!(Pi.write(Scope::Home, &[servers[0].clone(), servers[0].clone()]).is_ok());
}

#[test]
fn a_tool_is_shown_or_hidden_for_sure() {
    let both = |hidden: &[&str], direct: &[&str]| {
        [server("a", vec![words("hidden_tools", hidden), words("direct_tools", direct)])]
    };

    assert!(Pi.write(Scope::Project, &both(&["delete_*"], &["search"])).is_ok());
    assert!(refused(Scope::Project, &both(&["a"], &["a"])).contains("Take it out of one of them"));
    assert!(refused(Scope::Project, &both(&["a*"], &["*b"])).contains("nobody can say"));
}
