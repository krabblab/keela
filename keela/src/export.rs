//! Writes the setup that a target has as Keela source, for people who share it or use it elsewhere.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use keela_host::{
    Folders, Ownership, Plugin, PluginError, Targets, gather_with, home, printable, working_folder,
};

use keela_syntax::{Code, FormatError, Source, format};

use keela_target::{
    Block, Description, Hidden, Left, Scope, Suspect, Value, cover, hide, is_faithful, is_suspect,
    source, suspects,
};

use keela_types::{Problem, Project, checked, is_file_name, is_taken};

use crate::report::{Exported, Report, count};
use crate::{agree, shipped};

/// How many lines the source has about what is missing, beside those about places of the target. The
/// report has all of them.
const MOST_NAMED: usize = 50;

/// How many blocks and values a setup can have. Checking many more would take minutes.
const LARGEST: usize = 2_000;

/// How many reasons an error has, when nothing at all can be exported.
const MOST_REASONS: usize = 5;

pub fn run(name: &str, is_home: bool, output: Option<PathBuf>, is_reviewed: bool) -> Report {
    let mut report = Report::new("export");

    let output = output.unwrap_or_else(|| PathBuf::from(format!("{name}.keela")));
    let scope = if is_home { Scope::Home } else { Scope::Project };

    if let Err(why) = export(name, scope, &output, is_reviewed, &mut report) {
        report.stop(why);
    }

    report
}

fn export(
    name: &str,
    scope: Scope,
    output: &Path,
    is_reviewed: bool,
    report: &mut Report,
) -> Result<(), String> {
    let shown = printable(&output.display().to_string());

    // Nobody should answer questions first, and hear all this then.
    if output.extension().is_none_or(|ending| ending != "keela") {
        return Err(format!("{shown} is no name for a Keela file. End it with `.keela`"));
    }

    if !output.file_stem().and_then(|stem| stem.to_str()).is_some_and(is_file_name) {
        return Err(format!(
            "{shown} is no name for a Keela file. Begin it with a small letter, and use only letters, \
             digits, and `_`"
        ));
    }

    if let Some(folder) = output.parent().filter(|folder| !folder.as_os_str().is_empty())
        && !folder.is_dir()
    {
        let folder = printable(&folder.display().to_string());

        return Err(format!("the folder {folder} is not there. Create it, or choose another one"));
    }

    if fs::symlink_metadata(output).is_ok() {
        return Err(taken(&shown));
    }

    let (target, plugin) = installed(name)?;

    let Setup { mut blocks, mut left, places } = read(&target, &plugin, scope)?;

    if blocks.iter().map(size).sum::<usize>() > LARGEST {
        return Err(format!(
            "the setup of {} has more than {LARGEST} parts, which is too much for one file",
            target.title
        ));
    }

    let hidden = hide(&mut blocks, &target.name);

    cover(&mut left, &hidden);

    let review = suspects(&blocks, &hidden);
    let text = written(&target, &blocks, &left, places)?;

    let mut exported = Exported {
        file: output.display().to_string(),
        partial: !left.is_empty(),
        left,
        secrets: hidden.names().map(str::to_owned).collect(),
        review,
        is_seen: false,
    };

    let is_allowed = is_reviewed || exported.review.is_empty() || {
        let answer = agree::review(&exported.review);

        exported.is_seen = answer.is_some();
        answer.unwrap_or(false)
    };

    if is_allowed {
        put(output, &text).map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => taken(&shown),
            _ => format!("cannot write {shown}: {error}"),
        })?;

        report.summary = summary(&exported, &blocks, &hidden, &target);
    }

    report.exported = Some(exported);

    if is_allowed {
        Ok(())
    } else {
        Err("nothing is written, because some text looks like a secret. Take each secret out of \
             the setup that you have, or let its program read it from the environment. If there is \
             none, add `--reviewed`"
            .to_owned())
    }
}

/// How many blocks and values a block has, with itself.
fn size(block: &Block) -> usize {
    fn of(value: &Value) -> usize {
        match value {
            Value::Block(block) => size(block),
            Value::List(items) => items.iter().map(of).sum(),
            Value::Map(entries) => entries.iter().map(|(_, value)| of(value)).sum(),
            _ => 1,
        }
    }

    1 + block.fields.iter().map(|field| of(&field.value)).sum::<usize>()
}

fn taken(shown: &str) -> String {
    format!("{shown} is there already. Move it, or choose another name with `--output`")
}

/// Finds a target and its plugin, by the name of the target.
fn installed(name: &str) -> Result<(Description, Plugin), String> {
    let targets = Targets::open().map_err(|error| error.to_string())?;

    let (installed, wrong) = targets.usable();

    let Some(found) = installed.into_iter().find(|one| one.description.name == name) else {
        return Err(wrong.map_or_else(
            || {
                format!(
                    "no plugin for the target `{name}` is installed. Install one with {}. `keela \
                     target list` shows what is there",
                    shipped::command_for(name)
                )
            },
            |wrong| wrong.to_string(),
        ));
    };

    let plugin = targets.plugin(&found).map_err(|error| error.to_string())?;

    Ok((found.description, plugin))
}

/// What a target has, and everything that is missing in it.
struct Setup {
    blocks: Vec<Block>,
    left: Vec<Left>,
    /// How many of `left` are places of the target, which come first.
    places: usize,
}

/// Reads what the target has, and gives the blocks and everything that they leave out.
fn read(target: &Description, plugin: &Plugin, scope: Scope) -> Result<Setup, String> {
    let title = &target.title;

    let (root, elsewhere) = match scope {
        Scope::Project => (working_folder().map_err(|error| error.to_string())?, "Add `--home`"),
        Scope::Home => (home().ok_or("nobody knows your home folder")?, "Leave out `--home`"),
    };

    let nothing = |what: &str| {
        format!("{title} {what} {}. {elsewhere} to look at the other place", root.display())
    };

    // Only a person can say that a folder is somewhere else, and only of their home.
    let elsewhere = match scope {
        Scope::Project => Folders::new(),
        Scope::Home => Ownership::only_elsewhere(&root).map_err(|error| error.to_string())?,
    };

    let found = gather_with(&root, &elsewhere, target, scope)
        .map_err(|error| format!("cannot open {}: {error}", root.display()))?;

    if found.files.is_empty() && found.places_left.is_empty() && found.left.is_empty() {
        return Err(nothing("has nothing in"));
    }

    let export = plugin.export(target, scope, found.files).map_err(|error| {
        format!("the plugin for {title} cannot read the setup: {}", said(&error))
    })?;

    // The files inside of folders come last: there can be many, and few of them matter.
    let places = found.places_left.len();
    let mut left = [found.places_left, export.left, found.left].concat();

    if !export.blocks.is_empty() {
        return Ok(Setup { blocks: export.blocks, left, places });
    }

    cover(&mut left, &Hidden::default());

    let reasons: Vec<_> =
        left.iter().take(MOST_REASONS).map(|Left { what, why }| format!("{what}: {why}")).collect();

    let why = nothing("has nothing that a setup could say in");

    if reasons.is_empty() {
        Err(why)
    } else {
        Err(format!("{why}. Left out {}", reasons.join(", ")))
    }
}

/// What went wrong with an answer, without the texts in it: they are from the files of a person.
fn said(error: &PluginError) -> String {
    match error {
        PluginError::Unreadable(_) | PluginError::Wrong(_) => {
            "its answer breaks a rule of the protocol. Tell its author".to_owned()
        }

        PluginError::Failed(why) | PluginError::Ended(why) if is_suspect(why) => {
            "it says why, but with a text that looks like a secret".to_owned()
        }

        error => error.to_string(),
    }
}

/// The whole file, which is certain to pass `keela check` where this target is installed.
fn written(
    target: &Description,
    blocks: &[Block],
    left: &[Left],
    places: usize,
) -> Result<String, String> {
    let Description { name, title, version, .. } = target;

    let mut text = format!("// Exported from {title} by its plugin {version}.\n");

    if !left.is_empty() {
        text.push_str("//\n// This is only a part of the setup. It leaves out:\n");

        let most = places + MOST_NAMED;

        for Left { what, why } in left.iter().take(most) {
            text.push_str(&format!("// - {}: {}\n", printable(what), printable(why)));
        }

        if let Some(more @ 1..) = left.len().checked_sub(most) {
            text.push_str(&format!("// - {more} more\n"));
        }
    }

    text.push('\n');
    text.push_str(&source(blocks, name, |word| is_taken(word) || word == name));

    // The texts of a person can be in every message about their source, so nobody gets to see one.
    let broken = |code: Option<Code>| {
        let code = code.map(|code| format!(" ({})", code.text())).unwrap_or_default();

        format!("the plugin for {title} gives a setup with a mistake{code}. Tell its author")
    };

    let first = |problems: &[Problem]| broken(problems.first().map(|one| one.diagnostic.code));

    let source = Source::new("setup.keela", text).map_err(|_| broken(None))?;

    let text = format(&source).map_err(|error| match error {
        FormatError::Mistakes(found) => broken(found.first().map(|first| first.code)),
        FormatError::TooLarge => format!("the setup of {title} is too large for one file"),

        FormatError::Changed => {
            format!("Keela cannot lay out the setup of {title}, which is a mistake of Keela")
        }
    })?;

    let files = HashMap::from([("setup".to_owned(), text.clone())]);
    let project = Project::load(&files, "setup").map_err(|_| broken(None))?;
    let project = project.for_targets(vec![target.clone()]);
    let checked = checked(&project).map_err(|problems| first(&problems))?;

    let setup = keela_compiler::setup(&checked)
        .map_err(|_| broken(None))?
        .map_err(|problem| first(&[problem]))?;

    let (mistakes, _) = setup.verify(project.targets());

    if !mistakes.is_empty() {
        return Err(first(&mistakes));
    }

    if !is_faithful(blocks, &setup.blocks) {
        return Err(broken(None));
    }

    Ok(text)
}

/// Writes a new file, or none.
fn put(output: &Path, text: &str) -> io::Result<()> {
    let mut file = File::create_new(output)?;

    file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).inspect_err(|_| {
        let _ = fs::remove_file(output);
    })
}

fn summary(exported: &Exported, blocks: &[Block], hidden: &Hidden, target: &Description) -> String {
    let file = printable(&exported.file);

    let parts = count(blocks.len(), "part");
    let mut lines = vec![format!("Exported {parts} of the setup of {} into {file}.", target.title)];

    if exported.partial {
        lines.push("It is not all of it. The file says what is missing, too.".to_owned());
    }

    let names: Vec<_> = hidden.names().map(|name| format!("`{name}`")).collect();

    if !names.is_empty() {
        lines.push(format!(
            "It has no value of an `environment` or of `headers`. Whoever uses it needs one for {}.",
            names.join(", ")
        ));
    }

    lines.push("Read it before you share it: only you know what is private in it.".to_owned());
    lines.join("\n")
}

/// A line for each text that looks like a secret, without the text.
pub fn lines(review: &[Suspect]) -> Vec<String> {
    review.iter().map(|Suspect { place, why }| format!("{}: {why}", printable(place))).collect()
}
