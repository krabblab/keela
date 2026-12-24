//! The agent of the plugin `paper`, which does not exist: it asks no model, and shows how one can be started.
//!
//! It says what it got, so that a test can see it. The first word of a prompt can ask it for something else, such as
//! `Fail`, for the tests of what goes wrong.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

fn main() -> ExitCode {
    match answer() {
        Ok(answer) => {
            println!("{answer}");
            ExitCode::SUCCESS
        }

        Err(why) => {
            println!("{}", json!({ "error": why }));
            ExitCode::FAILURE
        }
    }
}

fn answer() -> Result<Value, String> {
    let mut arguments = std::env::args().skip(1);

    match (arguments.next().as_deref(), arguments.next()) {
        (Some("beat"), Some(file)) => return beat(Path::new(&file)),

        (Some("ask"), Some(tools)) if tools == "--tools" => {}
        _ => return Err("it can only be asked".to_owned()),
    }

    // The first flag is gone already.
    let mut arguments = std::iter::once("--tools".to_owned()).chain(arguments);

    let (mut role, mut tools, mut schema) = (String::new(), String::new(), None);

    while let Some(flag) = arguments.next() {
        let value = arguments.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let read = || fs::read_to_string(&value).map_err(|error| error.to_string());

        match flag.as_str() {
            "--role" => role = read()?,
            "--schema" => schema = Some(read()?),
            "--tools" => tools = value,
            // It changes nothing, so it can be allowed anything.
            "--write" | "--closed" => {}
            _ => return Err(format!("{flag} is not known")),
        }
    }

    let prompt = io::read_to_string(io::stdin()).map_err(|error| error.to_string())?;

    if prompt.starts_with("Fail") {
        return Err("the paper is wet".to_owned());
    }

    // Answers with what it is told, letter by letter.
    if let (Some(told), Some(_)) = (prompt.strip_prefix("Say "), &schema) {
        println!("{{\"made\":{told}}}");
        std::process::exit(0);
    }

    // Shows what it has to answer with.
    if let ("Schema", Some(schema)) = (prompt.as_str(), &schema) {
        fs::write("schema.json", schema).map_err(|error| error.to_string())?;

        return Err("it is in a file".to_owned());
    }

    let mut words = prompt.split_whitespace();

    if let (Some(word), file) = (words.next(), words.next().unwrap_or_default())
        && let Some(done) = does(word, Path::new(file))
    {
        return done;
    }

    let Some(schema) = schema else {
        return Ok(json!({ "said": format!("{role} | {tools} | {prompt}") }));
    };

    let schema: Value = serde_json::from_str(&schema).map_err(|error| error.to_string())?;
    let parts = schema["properties"].as_object().cloned().unwrap_or_default();

    let made: Map<_, _> = parts
        .into_iter()
        .map(|(name, part)| {
            let first = part["enum"].get(0).cloned();

            (name, first.unwrap_or_else(|| prompt.clone().into()))
        })
        .collect();

    Ok(json!({ "made": made }))
}

/// Something that a test asks for by the first word of a prompt.
fn does(word: &str, file: &Path) -> Option<Result<Value, String>> {
    Some(match word {
        "Inventory" => Ok(json!({ "said": looks() })),

        // Goes on without an end.
        "Wait" => beat(file),

        // Leaves something that goes on, in a group of its own.
        "Leave" => leave(file, true).map(|()| json!({ "said": "left" })),

        // The same without what it could be known by, and long enough to be seen.
        "Hide" => leave(file, false).map(|()| {
            thread::sleep(Duration::from_millis(1_500));

            json!({ "said": "hidden" })
        }),

        "Flood" => endless(&mut io::stdout(), b"and so on "),
        "Chatter" => endless(&mut io::stderr(), b"and so on "),

        "Garble" => {
            let _ = io::stdout().write_all(&[0xff, 0xfe]);

            Ok(Value::Null)
        }

        // Puts something else in the place of a file, which can be its own program.
        "Replace" => replace(file).map(|()| json!({ "said": "replaced" })),
        // Shows its key, or fails with it.
        "Betray" => Ok(json!({ "said": std::env::var("PAPER_KEY").unwrap_or_default() })),
        "Refuse" => Err(format!("{} is no key", std::env::var("PAPER_KEY").unwrap_or_default())),
        // The same where a message about it is cut: in its middle, at the start of what is kept, and in what the plugin says.
        "Lengthen" => {
            let key = std::env::var("PAPER_KEY").unwrap_or_default();

            Err(format!("{}{key}", "x".repeat(490)))
        }

        "Repeat" => Ok(json!({ "repeat": std::env::var("PAPER_KEY").unwrap_or_default() })),

        "Count" => count(file).map(|count| json!({ "said": count.to_string() })),
        _ => return None,
    })
}

/// What it got beside the prompt, one line for each.
fn looks() -> String {
    let folder = std::env::current_dir().unwrap_or_default();

    let mut lines = vec![format!("in {}", folder.display())];

    lines.extend(std::env::args().skip(1).map(|argument| format!("gets {argument}")));
    lines.extend(std::env::vars().map(|(name, _)| format!("has {name}")));

    let folders = std::env::var_os("PATH").unwrap_or_default();

    lines.extend(
        std::env::split_paths(&folders)
            .map(|folder| format!("looks for programs in {}", folder.display())),
    );

    lines.extend(std::env::args().take(1).map(|program| format!("runs as {program}")));

    lines.extend(
        ["TMPDIR", "TEMP", "TMP", "HOME"]
            .iter()
            .filter_map(|name| Some(format!("keeps files in {}", std::env::var(name).ok()?))),
    );

    // Whoever started this could have left them open.
    #[cfg(unix)]
    lines.extend(
        (3..20)
            .filter(|number| Path::new(&format!("/dev/fd/{number}")).exists())
            .map(|number| format!("holds {number}")),
    );

    #[cfg(unix)]
    for file in std::env::args().filter(|argument| Path::new(argument).is_absolute()) {
        use std::os::unix::fs::PermissionsExt;

        let mode =
            |path: &Path| path.metadata().map_or(0, |found| found.permissions().mode() & 0o777);

        let file = Path::new(&file);

        if file.extension().is_some_and(|ending| ending == "md") {
            let folder = file.parent().unwrap_or(file);

            lines.push(format!("modes {:o} {:o}", mode(folder), mode(file)));
        }
    }

    lines.join("\n")
}

/// Makes a file longer again and again, so that a test sees whether this still runs. It gives up in the end.
fn beat(file: &Path) -> Result<Value, String> {
    let mut file =
        File::options().append(true).create(true).open(file).map_err(|error| error.to_string())?;

    let start = Instant::now();

    while start.elapsed().as_secs() < 60 {
        let _ = file.write_all(b".");

        thread::sleep(Duration::from_millis(20));
    }

    Err("nobody stopped it".to_owned())
}

fn leave(file: &Path, keeps_environment: bool) -> Result<(), String> {
    let itself = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = Command::new(itself);

    command.arg("beat").arg(file);

    if !keeps_environment {
        command.env_clear().envs(std::env::var_os("SYSTEMROOT").map(|root| ("SYSTEMROOT", root)));
    }

    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);

    command.spawn().map_err(|error| error.to_string())?;

    // It is only worth looking for once it runs.
    while !file.exists() {
        thread::sleep(Duration::from_millis(5));
    }

    Ok(())
}

fn endless(to: &mut impl Write, text: &[u8]) -> Result<Value, String> {
    let start = Instant::now();

    while start.elapsed().as_secs() < 60 {
        let _ = to.write_all(text);
    }

    Err("nobody stopped it".to_owned())
}

fn replace(file: &Path) -> Result<(), String> {
    let new = file.with_extension("new");

    fs::copy(file, &new)
        .and_then(|_| File::options().append(true).open(&new)?.write_all(b"\n"))
        .and_then(|()| fs::rename(&new, file))
        .map_err(|error| error.to_string())
}

/// How many of these work at the same time, as far as this one sees.
fn count(folder: &Path) -> Result<usize, String> {
    let mine = folder.join(std::process::id().to_string());

    let text = |error: io::Error| error.to_string();

    fs::write(&mine, "").map_err(text)?;
    thread::sleep(Duration::from_millis(400));

    let count = fs::read_dir(folder).map_err(text)?.count();

    fs::remove_file(&mine).map_err(text)?;

    Ok(count)
}
