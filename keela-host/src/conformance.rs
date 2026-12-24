//! Tries a target plugin, so that its author knows that it behaves like the official ones.

use std::io;

use keela_target::{
    Block, Description, Existing, Outcome, PROTOCOL, Scope, Task, differences, sample_tasks,
    samples, verify,
};

use crate::fixtures::{self, Fixtures};
use crate::folders::Temporary;
use crate::plugins::{Plugin, PluginError};
use crate::trial::{Trial, names_in};

/// Something that every plugin has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    pub name: &'static str,
    /// What was wrong, if anything was.
    pub failure: Option<String>,
}

const SCOPES: [Scope; 2] = [Scope::Project, Scope::Home];

/// Asks a plugin everything, and says which requirements it meets. It runs in an empty folder that
/// goes away again. With fixtures, it also has to deal with each of them.
///
/// # Errors
///
/// Fails when that folder cannot be made.
pub fn examine(plugin: &Plugin, fixtures: Option<&Fixtures>) -> io::Result<Vec<Requirement>> {
    let folder = Temporary::new("conformance")?;
    let plugin = plugin.clone().in_folder(folder.path().to_owned());
    let mut told = Vec::new();

    let mut require = |name, found: Result<(), String>| {
        told.push(Requirement { name, failure: found.err() });
    };

    let description = plugin.describe();

    require(
        "It describes its target",
        description.as_ref().map(drop).map_err(PluginError::to_string),
    );

    require(
        "It refuses a version of the protocol that it does not know",
        refuses_a_version(&plugin),
    );

    require("It answers what is no question with an error", survives_nonsense(&plugin));

    // Everything else needs to know what the target has.
    if let Ok(description) = &description {
        require("It writes a setup that uses all it has", writes(&plugin, description));
        require("Everything it says it has changes something", uses(&plugin, description));

        require(
            "What it names in its description is in what it writes",
            names(&plugin, description),
        );

        require("It writes the same for the same setup", repeats(&plugin, description));
        require("What it writes can be applied and removed", goes_away(&plugin, description));
        require("It exports what is there, also when it is broken", exports(&plugin, description));

        if let Some((task, others)) = sample_tasks(description) {
            require("It starts its agent as it may", starts(&plugin, description, &task, &others));

            require(
                "Everything that counts for its agent changes how it starts",
                holds(&plugin, description, &task, &others),
            );

            require("It says what its agent answered, and when there is no answer", hears(&plugin));
        }

        for (name, found) in
            fixtures.map(|all| fixtures::examine(&plugin, description, all)).unwrap_or_default()
        {
            require(name, found);
        }
    }

    require("It writes no file itself", wrote_nothing(&folder));

    Ok(told)
}

fn refuses_a_version(plugin: &Plugin) -> Result<(), String> {
    // A later version can ask in a way that nobody knows today.
    let question = format!(r#"{{"protocol":{},"later":["describe"]}}"#, u32::MAX);

    match plugin.answer_to(question.into_bytes()) {
        Err(PluginError::Version(versions)) if versions.contains(&PROTOCOL) => Ok(()),
        Err(error) => Err(error.to_string()),
        Ok(_) => Err("it answered a question that it cannot know".to_owned()),
    }
}

fn survives_nonsense(plugin: &Plugin) -> Result<(), String> {
    for question in [
        String::new(),
        "nothing".to_owned(),
        format!(r#"{{"protocol":{PROTOCOL}}}"#),
        format!(r#"{{"protocol":{PROTOCOL},"ask":"dance"}}"#),
    ] {
        match plugin.answer_to(question.clone().into_bytes()) {
            Err(PluginError::Failed(_)) => {}
            Err(error) => return Err(format!("asked {question:?}, {error}")),
            Ok(_) => return Err(format!("it answered {question:?}")),
        }
    }

    Ok(())
}

fn writes(plugin: &Plugin, description: &Description) -> Result<(), String> {
    for blocks in &samples(description) {
        let mistakes = verify(blocks, std::slice::from_ref(description)).mistakes;

        if let Some(mistake) = mistakes.first() {
            return Err(format!("its description contradicts itself: {}", mistake.message));
        }
    }

    let mut has_written = false;

    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        for blocks in &samples(&description.in_scope(scope)) {
            let outputs = plugin
                .write(description, scope, blocks)
                .map_err(|error| error.to_string())?
                .outputs;

            if blocks.is_empty() && !outputs.is_empty() {
                return Err("it writes something for a setup with nothing in it".to_owned());
            }

            has_written |= !outputs.is_empty();
        }
    }

    if has_written { Ok(()) } else { Err("it writes nothing".to_owned()) }
}

/// Leaves out or changes one thing after another. When the answer stays the same, a setup would do less
/// than it says.
fn uses(plugin: &Plugin, description: &Description) -> Result<(), String> {
    let ask = |scope: Scope, blocks: &[Block]| match plugin.write(description, scope, blocks) {
        // A refusal is an answer, too: somebody hears that the setup needs what is missing.
        Err(PluginError::Failed(why)) => Ok(Err(why)),
        // A command that differs changes nothing for the agent.
        answer => answer.map(|proposal| Ok(proposal.outputs)).map_err(|error| error.to_string()),
    };

    // One scope is enough, because some things are only for a project or only for a home.
    let mut useless: Option<Vec<String>> = None;

    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        let here = description.in_scope(scope);
        let [_, whole] = samples(&here);
        let all = ask(scope, &whole)?;

        let mut same = Vec::new();

        for (name, blocks) in differences(&here) {
            if ask(scope, &blocks)? == all {
                same.push(name);
            }
        }

        useless = Some(match useless {
            Some(before) => before.into_iter().filter(|name| same.contains(name)).collect(),
            None => same,
        });
    }

    match useless.unwrap_or_default().first() {
        Some(name) => Err(format!("`{name}` is in the description, and it makes no difference")),

        None => Ok(()),
    }
}

/// Looks for each file that another one hides, and each program for a person, in what the plugin writes. A person
/// would never hear of a file that is not there, and trust more programs than there are commands for.
fn names(plugin: &Plugin, description: &Description) -> Result<(), String> {
    let mut programs = description.programs.clone();

    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        let here = description.in_scope(scope);
        let [_, whole] = samples(&here);

        let mut left: Vec<_> = description.hiding.iter().filter(|one| one.scope == scope).collect();

        // With an option, a target can write something to another place, so each is left out once, too.
        let others = differences(&here).map(|(_, blocks)| blocks);

        for blocks in std::iter::once(whole).chain(others) {
            if left.is_empty() && programs.is_empty() {
                break;
            }

            // It can need what is left out, and says so then.
            if let Ok(proposal) = plugin.write(description, scope, &blocks) {
                left.retain(|one| proposal.outputs.iter().all(|out| out.path() != one.hides));
                programs
                    .retain(|one| proposal.commands.iter().all(|command| command.words[0] != *one));
            }
        }

        if let Some(one) = left.first() {
            return Err(format!(
                "it says that {} hides {}, and writes no such file for any setup that was tried",
                one.path, one.hides
            ));
        }
    }

    match programs.first() {
        Some(one) => Err(format!(
            "it names the program `{one}`, and leaves no command of it for any setup that was tried"
        )),

        None => Ok(()),
    }
}

fn repeats(plugin: &Plugin, description: &Description) -> Result<(), String> {
    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        for blocks in samples(&description.in_scope(scope)) {
            let ask =
                || plugin.write(description, scope, &blocks).map_err(|error| error.to_string());

            if ask()? != ask()? {
                return Err("two answers to the same question differ".to_owned());
            }
        }
    }

    Ok(())
}

/// Applies the setup that uses everything, and takes it away again.
fn goes_away(plugin: &Plugin, description: &Description) -> Result<(), String> {
    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        let [_, whole] = samples(&description.in_scope(scope));

        let outputs =
            plugin.write(description, scope, &whole).map_err(|error| error.to_string())?.outputs;

        let mut trial = Trial::new(description, scope, &[])?;

        trial.apply(&outputs)?;
        trial.remove()?;
        trial.is_empty()?;
    }

    Ok(())
}

fn exports(plugin: &Plugin, description: &Description) -> Result<(), String> {
    for scope in SCOPES.into_iter().filter(|scope| has_place(description, *scope)) {
        let nothing = plugin
            .export(description, scope, Vec::new())
            .map_err(|error| format!("without files, {error}"))?;

        if !nothing.blocks.is_empty() || !nothing.left.is_empty() {
            return Err("it finds something although there are no files".to_owned());
        }

        let places = description.reads.iter().filter(|place| place.scope == scope);

        let broken = places.map(|place| {
            let path = match (place.pattern(), place.path.strip_suffix('/')) {
                (Some(pattern), _) => pattern.path("broken"),
                (None, Some(folder)) => format!("{folder}/broken.json"),
                (None, None) => place.path.clone(),
            };

            Existing { path, text: "{\"a\": [1,\n\u{0}\u{202e}]".to_owned(), is_executable: false }
        });

        // It can say that it cannot read them, but it has to say something.
        match plugin.export(description, scope, broken.collect()) {
            Ok(_) | Err(PluginError::Failed(_)) => {}
            Err(error) => return Err(format!("with broken files, {error}")),
        }
    }

    Ok(())
}

/// Asks how the agent is started, twice for the task with everything.
fn starts(
    plugin: &Plugin,
    description: &Description,
    task: &Task,
    others: &[(String, Task)],
) -> Result<(), String> {
    let ask = |task| plugin.call(description, task).map_err(|error| error.to_string());

    if ask(task)? != ask(task)? {
        return Err("two answers to the same question differ".to_owned());
    }

    for (name, other) in others {
        match plugin.call(description, other) {
            // It can need what is left out.
            Ok(_) | Err(PluginError::Failed(_)) => {}
            Err(error) => return Err(format!("with another task ({name}), {error}")),
        }
    }

    Ok(())
}

/// Leaves out or changes one thing after another. When the start stays the same, the agent would be held to less
/// than somebody agreed to, or never hear what it has to do.
fn holds(
    plugin: &Plugin,
    description: &Description,
    task: &Task,
    others: &[(String, Task)],
) -> Result<(), String> {
    let ask = |task| match plugin.call(description, task) {
        Err(PluginError::Failed(why)) => Ok(Err(why)),
        answer => answer.map(Ok).map_err(|error| error.to_string()),
    };

    let whole = ask(task)?;

    for (name, other) in others {
        if ask(other)? == whole {
            return Err(format!("{name} makes no difference"));
        }
    }

    Ok(())
}

/// Shows it what no agent should print. An agent that failed without a word has no answer, and everything else can
/// be one or not.
fn hears(plugin: &Plugin) -> Result<(), String> {
    for (status, output) in [
        (1, ""),
        (0, ""),
        (0, "{\"a\": [1,\n\u{0}\u{202e}]"),
        (0, "null"),
        (1, "yes"),
        (137, "{\"a\": 1}"),
    ] {
        for has_schema in [true, false] {
            let outcome = Outcome {
                status,
                output: output.to_owned(),
                errors: "no paper".to_owned(),
                has_schema,
            };

            match plugin.reply(outcome) {
                Err(PluginError::Failed(_)) => {}

                Ok(_) if output.is_empty() => {
                    return Err(format!(
                        "it finds an answer where the agent wrote nothing and ended with {status}"
                    ));
                }

                Ok(_) => {}

                Err(error) => {
                    return Err(format!("with {status} and the output {output:?}, {error}"));
                }
            }
        }
    }

    Ok(())
}

fn has_place(description: &Description, scope: Scope) -> bool {
    description.places.iter().any(|place| place.scope == scope)
}

/// Whether a plugin left something in the folder that it ran in.
fn wrote_nothing(folder: &Temporary) -> Result<(), String> {
    const SHOWN: usize = 5;

    let names = names_in(folder.path())?;

    if names.is_empty() {
        return Ok(());
    }

    let shown: Vec<_> = names.iter().take(SHOWN).map(|name| format!("`{name}`")).collect();
    let more = if names.len() > SHOWN { ", and more" } else { "" };

    Err(format!("it wrote {}{more}", shown.join(", ")))
}
