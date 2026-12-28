//! Whole setups that the author of a plugin keeps as files, to try the plugin with.
//!
//! Each fixture is a folder with a `project/` or a `home/` in it, which has the files as they would be there.
//! Beside it can be what the plugin has to answer: `export.json` and `write.json`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use keela_target::{
    Block, Description, Existing, Export, Output, Part, Scope, Value, hide, is_faithful, samples,
};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::existing::gather;
use crate::plugins::Plugin;
use crate::trial::Trial;

const EXPORT: &str = "export.json";
const WRITE: &str = "write.json";

/// The fixtures in one folder.
#[derive(Debug)]
pub struct Fixtures {
    all: Vec<Fixture>,
    is_recording: bool,
}

#[derive(Debug)]
struct Fixture {
    /// How it is called in a message.
    name: String,
    folder: PathBuf,
    scope: Scope,
}

impl Fixtures {
    /// Looks for fixtures. With `is_recording`, an answer that is not stored yet will be.
    ///
    /// # Errors
    ///
    /// Fails when there is none, and when a folder is no fixture.
    pub fn open(folder: &Path, is_recording: bool) -> Result<Self, String> {
        let shown = folder.display();
        let wrong = |error| format!("cannot open the fixtures in {shown}: {error}");

        let mut all = Vec::new();

        for entry in fs::read_dir(folder).map_err(wrong)? {
            let folder = entry.map_err(wrong)?.path();

            if !folder.is_dir() {
                continue;
            }

            let has = |name: &str| folder.join(name).is_dir();
            let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();

            let scope = match (has("project"), has("home")) {
                (true, false) => Scope::Project,
                (false, true) => Scope::Home,

                _ => {
                    return Err(format!(
                        "the fixture `{name}` in {shown} needs either a folder `project` or a folder `home`, with \
                         the files that are there"
                    ));
                }
            };

            all.push(Fixture { name, folder, scope });
        }

        if all.is_empty() {
            return Err(format!(
                "{shown} has no fixtures. Give each one a folder of its own, and in there a folder `project` or \
                 `home` with the files of a setup"
            ));
        }

        all.sort_by(|one, other| one.name.cmp(&other.name));

        Ok(Self { all, is_recording })
    }
}

/// What a plugin made of one fixture.
struct Answers<'f> {
    fixture: &'f Fixture,
    files: Vec<Existing>,
    export: Export,
    /// The blocks as a file of Keela has them, without any value of a secret.
    blocks: Vec<Block>,
}

/// Tries every fixture, and says which requirements the plugin meets.
pub fn examine(
    plugin: &Plugin,
    description: &Description,
    fixtures: &Fixtures,
) -> Vec<(&'static str, Result<(), String>)> {
    let mut answers = Vec::new();
    let mut exported = Ok(());

    for fixture in &fixtures.all {
        match export(plugin, description, fixture) {
            Ok(answer) => answers.push(answer),
            Err(why) if exported.is_ok() => exported = Err(format!("{}: {why}", fixture.name)),

            Err(_) => {}
        }
    }

    let each = |check: &dyn Fn(&Answers<'_>) -> Result<(), String>| {
        answers.iter().try_for_each(|answer| {
            check(answer).map_err(|why| format!("{}: {why}", answer.fixture.name))
        })
    };

    vec![
        ("It exports every fixture", exported),
        (
            "It gives the answers that are stored with a fixture",
            each(&|answer| is_stored(plugin, description, answer, fixtures.is_recording)),
        ),
        (
            "It writes every fixture so that an export says the same again",
            each(&|answer| comes_back(plugin, description, answer)),
        ),
        (
            "It can be applied beside every fixture, and removed without a trace",
            each(&|answer| leaves_alone(plugin, description, answer)),
        ),
    ]
}

fn export<'f>(
    plugin: &Plugin,
    description: &Description,
    fixture: &'f Fixture,
) -> Result<Answers<'f>, String> {
    let place = match fixture.scope {
        Scope::Project => "project",
        Scope::Home => "home",
    };

    let found = gather(&fixture.folder.join(place), description, fixture.scope)
        .map_err(|error| error.to_string())?;

    if let Some(left) = found.places_left.iter().chain(&found.left).next() {
        return Err(format!("{} cannot be read: {}", left.what, left.why));
    }

    if found.files.is_empty() {
        return Err(format!("`{place}` has no file that the target says it reads"));
    }

    let export = plugin
        .export(description, fixture.scope, found.files.clone())
        .map_err(|error| error.to_string())?;

    if export.blocks.is_empty() && export.left.is_empty() {
        return Err(
            "it has files, and the plugin says nothing about them, not even in `left`".to_owned()
        );
    }

    let mut blocks = export.blocks.clone();

    hide(&mut blocks, &description.name);

    Ok(Answers { fixture, files: found.files, export, blocks })
}

fn is_stored(
    plugin: &Plugin,
    description: &Description,
    answers: &Answers<'_>,
    is_recording: bool,
) -> Result<(), String> {
    let Answers { fixture, export, blocks, .. } = answers;

    let proposal =
        plugin.write(description, fixture.scope, blocks).map_err(|error| error.to_string())?;

    compare(&fixture.folder.join(EXPORT), export, is_recording)?;
    compare(&fixture.folder.join(WRITE), &proposal, is_recording)
}

/// Compares an answer with the stored one. When there is none, it can be stored now.
fn compare<T: Serialize + DeserializeOwned + PartialEq>(
    path: &Path,
    answer: &T,
    is_recording: bool,
) -> Result<(), String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let shown = |error: &dyn std::fmt::Display| format!("`{name}`: {error}");

    let text = match fs::read_to_string(path) {
        Ok(text) => text,

        Err(error) if error.kind() == ErrorKind::NotFound => {
            if !is_recording {
                return Err(format!(
                    "it has no `{name}` to compare with. Store the answer with `--record`, and read it"
                ));
            }

            let text = serde_json::to_string_pretty(answer).map_err(|error| shown(&error))?;

            return fs::write(path, format!("{text}\n")).map_err(|error| shown(&error));
        }

        Err(error) => return Err(shown(&error)),
    };

    let stored: T = serde_json::from_str(&text).map_err(|error| shown(&error))?;

    if stored == *answer {
        return Ok(());
    }

    let whole = |one: &T| serde_json::to_string_pretty(one).unwrap_or_default();
    let (stored, answer) = (whole(&stored), whole(answer));

    // The first line that differs is enough to find the rest.
    let mut lines = answer.lines();
    let mut wanted = stored.lines().map(str::trim);

    let found =
        lines.by_ref().map(str::trim).enumerate().find(|(_, line)| wanted.next() != Some(line));

    let place = found.map_or_else(
        || "it ends too early".to_owned(),
        |(index, line)| format!("line {} is {line}", index + 1),
    );

    Err(format!(
        "it answers something else than `{name}`: {place}. When the new answer is right, delete that file, and \
         record it again with `--record`"
    ))
}

/// Applies what was exported in an empty place, and exports that.
fn comes_back(
    plugin: &Plugin,
    description: &Description,
    answers: &Answers<'_>,
) -> Result<(), String> {
    let Answers { fixture, blocks, .. } = answers;

    let outputs = plugin
        .write(description, fixture.scope, blocks)
        .map_err(|error| error.to_string())?
        .outputs;

    let mut trial = Trial::new(description, fixture.scope, &[])?;
    let found = trial.apply(&outputs)?;

    let mut again = plugin
        .export(description, fixture.scope, found.files)
        .map_err(|error| error.to_string())?
        .blocks;

    hide(&mut again, &description.name);

    let (before, after) = (without_names(blocks), without_names(&again));

    if is_faithful(&before, &after) {
        return Ok(());
    }

    let differs = before
        .iter()
        .find(|block| !is_faithful(std::slice::from_ref(block), &with_name(&after, block)))
        .or_else(|| after.iter().find(|block| with_name(&before, block).is_empty()));

    let differs = differs
        .map_or_else(String::new, |block| format!(" The {} `{}` differs", block.kind, block.name));

    Err(format!("the setup says something else once it was written and exported again.{differs}"))
}

fn with_name(blocks: &[Block], one: &Block) -> Vec<Block> {
    let is_one = |block: &&Block| (&block.kind, &block.name) == (&one.kind, &one.name);

    blocks.iter().filter(is_one).cloned().collect()
}

/// The blocks without the names of their secrets. A value in a file does not say which name it came from.
fn without_names(blocks: &[Block]) -> Vec<Block> {
    fn of(value: &Value) -> Value {
        match value {
            Value::Secret(_) => Value::Secret(vec![Part::Secret(String::new())]),
            Value::List(items) => Value::List(items.iter().map(of).collect()),
            Value::Block(block) => Value::Block(inside(block)),

            Value::Map(entries) => {
                Value::Map(entries.iter().map(|(name, value)| (name.clone(), of(value))).collect())
            }

            other => other.clone(),
        }
    }

    fn inside(block: &Block) -> Block {
        let mut block = block.clone();

        for field in &mut block.fields {
            field.value = of(&field.value);
        }

        block
    }

    blocks.iter().map(inside).collect()
}

/// Applies a setup with everything beside the files of a fixture, and takes it away again.
fn leaves_alone(
    plugin: &Plugin,
    description: &Description,
    answers: &Answers<'_>,
) -> Result<(), String> {
    let Answers { fixture, files, .. } = answers;
    let [_, whole] = samples(&description.in_scope(fixture.scope));

    let outputs = plugin
        .write(description, fixture.scope, &whole)
        .map_err(|error| error.to_string())?
        .outputs;

    let mut trial = Trial::new(description, fixture.scope, files)?;

    // The sample can have a setting that is there with another value. Keela would ask about that.
    let fitting = trial.fitting(&outputs)?;

    // But nothing in a fixture has the names of the sample, so no whole file can be in the way.
    let is_whole =
        |output: &&Output| matches!(output, Output::File { .. } | Output::Section { .. });

    if let Some(output) = outputs.iter().filter(is_whole).find(|output| !fitting.contains(output)) {
        return Err(format!(
            "it writes {} as a whole, which is there already and has other things in it. Change only an entry, \
             or use another file",
            output.path()
        ));
    }

    if fitting.is_empty() && !outputs.is_empty() {
        return Err("nothing that it writes can be added to the files that are there".to_owned());
    }

    let applied = trial.apply(&fitting)?;

    plugin.export(description, fixture.scope, applied.files).map_err(|error| error.to_string())?;

    let after = trial.remove()?.files;

    let is_there = |file: &Existing| {
        after.iter().any(|other| (&other.path, &other.text) == (&file.path, &file.text))
    };

    if let Some(file) = files.iter().find(|file| !is_there(file)) {
        return Err(format!("once it is removed, {} is not as it was", file.path));
    }

    match after.iter().find(|file| !files.iter().any(|other| other.path == file.path)) {
        Some(file) => Err(format!("once it is removed, {} is still there", file.path)),
        None => Ok(()),
    }
}
