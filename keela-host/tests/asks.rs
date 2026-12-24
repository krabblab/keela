//! A plugin gives work to an agent that asks no model, from the question to the answer.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use keela_host::{Plugin, PluginError};
use keela_target::{Argument, Call, Description, Outcome, Task, sample_tasks};

/// A folder that goes away again.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("asks-{name}"));
        let _ = fs::remove_dir_all(&folder);

        fs::create_dir_all(&folder).unwrap();

        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plugin(arguments: &[&str]) -> Plugin {
    let arguments = arguments.iter().map(ToString::to_string).collect();

    Plugin::new(env!("CARGO_BIN_EXE_keela-paper"), arguments)
}

fn description() -> Description {
    plugin(&[]).describe().unwrap()
}

fn task() -> Task {
    sample_tasks(&description()).unwrap().0
}

/// Starts the made-up agent as the plugin says.
fn start(folder: &Folder, call: &Call, has_schema: bool) -> Outcome {
    for file in &call.files {
        fs::write(folder.0.join(&file.name), &file.text).unwrap();
    }

    let arguments = call.arguments.iter().map(|argument| match argument {
        Argument::Text(text) => text.into(),
        Argument::Schema(text) => text.into(),
        Argument::File(name) => folder.0.join(name).into_os_string(),
    });

    let mut agent = Command::new(env!("CARGO_BIN_EXE_keela-paper-agent"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    agent.stdin.take().unwrap().write_all(call.input.as_bytes()).unwrap();

    let ended = agent.wait_with_output().unwrap();

    Outcome {
        status: ended.status.code().unwrap(),
        output: String::from_utf8(ended.stdout).unwrap(),
        errors: String::from_utf8(ended.stderr).unwrap(),
        has_schema,
    }
}

fn ask(folder: &Folder, task: &Task) -> Result<String, PluginError> {
    let call = plugin(&[]).call(&description(), task).unwrap();

    let outcome = start(folder, &call, task.schema.is_some());

    plugin(&[]).reply(outcome).map(|reply| reply.text)
}

#[test]
fn an_agent_gets_the_whole_task_and_its_answer_comes_back() {
    let folder = Folder::new("whole");
    let typed = task();
    let role = typed.agent.field("instructions").unwrap().value.as_text().unwrap();

    let answer = ask(&folder, &typed).unwrap();
    let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();

    assert_eq!(answer, serde_json::json!({ "verdict": "yes", "why": typed.prompt }));

    let plain = Task { schema: None, ..typed.clone() };

    assert_eq!(ask(&folder, &plain).unwrap(), format!("{role} | read | {}", typed.prompt));

    let failing = Task { prompt: "Fail.".to_owned(), ..typed };

    assert_eq!(ask(&folder, &failing).unwrap_err().to_string(), "it says: the paper is wet");
}

#[test]
fn a_plugin_cannot_start_what_it_likes() {
    let shown = "it puts the prompt or the instructions into the arguments, which every user of the computer can see. \
                 Use the input or a file";

    for (how, wanted) in [
        ("climbs", "a file for its agent needs a plain name without a folder"),
        ("shouts", shown),
        ("leaks", "it gives its agent something that looks like a secret"),
    ] {
        let error = plugin(&["--broken", how]).call(&description(), &task()).unwrap_err();

        assert!(error.to_string().starts_with(wanted), "{how}: {error}");
    }

    let error = plugin(&["--broken", "borrows"]).call(&description(), &task()).unwrap_err();

    assert!(error.to_string().contains("unknown field `program`"), "{error}");
}

#[test]
fn a_failed_agent_has_no_answer_whatever_its_plugin_says() {
    let answered = |status, output: &str, has_schema| {
        let outcome =
            Outcome { status, output: output.to_owned(), errors: String::new(), has_schema };

        plugin(&["--broken", "trusts"]).reply(outcome).map(|reply| reply.text)
    };

    assert_eq!(answered(0, "{\"a\":1}", true).unwrap(), "{\"a\":1}");

    for status in [1, 137] {
        let error = answered(status, "{\"a\":1}", true).unwrap_err().to_string();

        assert!(error.contains(&format!("although its agent ended with {status}")), "{error}");
    }

    let error = answered(0, "Yes, it is.", true).unwrap_err().to_string();

    assert!(error.contains("not one JSON value"), "{error}");
    assert_eq!(answered(0, "Yes, it is.", false).unwrap(), "Yes, it is.");
}

/// What nobody can see takes six times as much on its way to the plugin.
#[test]
fn an_output_that_does_not_fit_is_named_before_a_plugin_runs() {
    let outcome = |letter: &str| Outcome {
        status: 0,
        output: letter.repeat(4_000_000),
        errors: String::new(),
        has_schema: false,
    };

    let error = plugin(&[]).reply(outcome("\u{1}")).unwrap_err().to_string();

    assert_eq!(error, "what it has to read is longer than 16000000 bytes");

    let error = plugin(&[]).reply(outcome("a")).unwrap_err().to_string();

    assert_eq!(error, "it says: it wrote no answer that can be read");
}
