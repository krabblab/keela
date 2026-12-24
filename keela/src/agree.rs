//! Asks the user before a program may do something outside of itself.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::path::{Component, Path};

use keela_host::{
    Agents, Asked, Cache, Exposed, Exposure, Here, Permissions, printable, working_folder,
};

use keela_target::{Asks, Description, Grant, Suspect, quoted};

use crate::export;

/// What everybody should know who lets a program run commands.
pub const COMMANDS: &str =
    "A command can do everything that you can, also what is not in this list.";

/// What everybody should know who lets a program ask agents.
pub const AGENTS: &str = "Keela cannot check that an agent keeps to this list. What it reads goes to whoever runs its \
                          model.";

/// What everybody should know who builds a program that writes and asks. Nobody knows here what is there.
pub const ELSEWHERE: &str = "If it or its agents may write the settings of an agent, the files of Keela, or a folder of `PATH`, where it \
                             runs, it can run anything there.";

/// What a yes to agents is worth. A built program asks for none.
const KEPT: &str = "A yes is kept. It also counts after the agent is updated.";

/// How many reasons one line has. The first ones are enough to say no.
const MOST_REASONS: usize = 5;

/// How many letters a question has. In a longer one, what is dangerous would scroll away.
const MOST_LETTERS: usize = 10_000;

/// One thing that a program may do, for people.
pub struct Line {
    text: String,
    /// More about it, each in a line of its own.
    inside: Vec<String>,
}

impl Line {
    /// The same without a line break.
    pub fn flat(&self) -> String {
        if self.inside.is_empty() {
            return self.text.clone();
        }

        let inside: Vec<_> = self.inside.iter().map(|line| line.trim()).collect();

        format!("{} ({})", self.text, inside.join("; "))
    }
}

impl std::fmt::Display for Line {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "  {}", self.text)?;

        self.inside.iter().try_for_each(|line| write!(out, "\n    {line}"))
    }
}

/// What a limit is worth that a plugin says its agent holds.
pub const UNTESTED: &str = "Keela cannot test what a plugin says about its agent";

/// Code of others that is a part of a program.
pub struct Origin {
    /// Where it comes from, for people.
    pub shown: String,
    /// What it is. Somebody can change the checksum in a project, and then the same place has other code.
    pub sha256: String,
}

/// Makes sure that the user agreed to what a program asks for, or says why it cannot run. The code of others
/// that is a part of it may do the same, so another version of that needs another answer.
pub fn ask(
    file: &Path,
    permissions: &Permissions,
    agents: &Agents,
    chosen: &[&Grant],
    origins: &[Origin],
) -> Result<(), String> {
    if permissions.is_empty() {
        return Ok(());
    }

    let name = printable(&file.display().to_string());

    let lost = |error: io::Error| {
        format!("cannot find {name} or this folder any more, to ask what it may do: {error}")
    };

    let folder = working_folder().map_err(lost)?;
    let asked = permissions.asked(&folder);

    let places = asked
        .iter()
        .map(|asked| Line { text: printable(&line(asked, &folder)), inside: Vec::new() });

    let exposed: BTreeMap<&str, Vec<String>> = permissions
        .ask
        .iter()
        .map(|target| (&**target, agents.exposed(Some(target), permissions, chosen, &folder)))
        .filter(|(_, exposed)| !exposed.is_empty())
        .map(|(target, exposed)| (target, exposed.iter().map(can_run).collect()))
        .collect();

    // Without an agent, there is no other line for it.
    let of_keela = if permissions.ask.is_empty() {
        agents.exposed(None, permissions, chosen, &folder)
    } else {
        Vec::new()
    };

    let of_keela: Vec<_> = of_keela
        .iter()
        .map(|exposed| Line { text: can_change(exposed), inside: Vec::new() })
        .collect();

    let is_exposed = !exposed.is_empty() || !of_keela.is_empty();

    let reasons: Vec<_> = exposed
        .values()
        .flatten()
        .cloned()
        .chain(of_keela.iter().map(Line::flat))
        .map(String::into_bytes)
        .collect();

    let targets = by_danger(permissions, chosen, |target| exposed.contains_key(target))
        .into_iter()
        .map(|target| {
            let mut line = asks(target, agents, chosen, &quoted(&shown(&folder)));

            line.inside.splice(..0, exposed.get(&**target).into_iter().flatten().cloned());
            line
        });

    let lines: Vec<_> = of_keela.into_iter().chain(targets).chain(places).collect();

    let mut what = agreement(&file.canonicalize().map_err(lost)?, &folder, &asked, origins);

    what.extend(together(&agreed_agents(permissions, agents, chosen)));

    // A folder of `PATH` can be a new one.
    what.extend(together(&reasons));

    let cache = Cache::open();

    if cache.as_ref().is_some_and(|cache| cache.is_agreed(&what)) {
        return Ok(());
    }

    let letters: usize = lines.iter().map(|line| line.to_string().chars().count()).sum();

    if letters > MOST_LETTERS {
        return Err(format!(
            "what {name} wants is too long for a question. It has {letters} letters, and nobody reads more than \
             {MOST_LETTERS} before agreeing. Name folders in place of files, or split the program"
        ));
    }

    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(format!(
            "{name} wants to {}. Nobody is here to agree, so run it with `--allow` if that is right",
            lines.iter().map(Line::flat).collect::<Vec<_>>().join(", ")
        ));
    }

    let mut warnings = warnings(permissions, chosen.iter().copied(), is_exposed);

    if !permissions.ask.is_empty() {
        warnings.push(KEPT);
    }

    if !is_yes(&name, &lines, &warnings, origins)
        .map_err(|error| format!("cannot ask about {name}: {error}"))?
    {
        return Err(format!("{name} did not run, because you did not agree"));
    }

    if let Some(cache) = cache {
        cache.agree(&what);
    }

    Ok(())
}

/// One place for people, which also says where it is when the path alone does not.
fn line(Asked { what, path, written, real }: &Asked, folder: &Path) -> String {
    let climbs = Path::new(path).components().any(|part| part == Component::ParentDir);

    match real {
        Ok(real) if real == folder => format!("{what} everything in {}", quoted(&shown(real))),

        Ok(real) if climbs || real != written => {
            format!("{what} {}, which is {}", quoted(path), quoted(&shown(real)))
        }

        Ok(_) => format!("{what} {}", quoted(path)),
        Err(_) => format!("{what} {}, which cannot be found", quoted(path)),
    }
}

/// One in its name would end the path early, and the rest would look like Keela's own words.
fn shown(path: &Path) -> String {
    path.display().to_string().replace('`', "\u{fffd}")
}

/// One target whose agent can be asked, with the program that would run and what each agent may do.
fn asks(target: &str, agents: &Agents, chosen: &[&Grant], folder: &str) -> Line {
    let text = match agents.of(target) {
        Some(Ok(Here { installed, program })) => format!(
            "ask {} ({}), with your account and money",
            installed.description.title,
            quoted(&shown(program))
        ),

        Some(Err(why)) => format!("ask `{target}`, which cannot be asked now: {why}"),
        None => format!("ask `{target}`"),
    };

    let mut inside = about(target, chosen.iter().copied(), folder);

    if let Some(Ok(Here { installed, .. })) = agents.of(target) {
        inside.extend(
            environment(&installed.description)
                .map(|variables| format!("all of them get {variables}")),
        );
    }

    Line { text: printable(&text), inside }
}

/// Who can make anything run without a permission for it, and how.
fn can_run(exposed: &Exposed) -> String {
    let names: Vec<_> = exposed.agents.iter().map(|name| format!("`{name}`")).collect();
    let who = if names.is_empty() { "this program".to_owned() } else { names.join(", ") };

    format!("{who} can {}", can_change(exposed))
}

fn can_change(exposed: &Exposed) -> String {
    let mut what: Vec<_> = exposed
        .what
        .iter()
        .map(|exposure| match exposure {
            Exposure::Settings(title) => format!("the settings of {title}"),
            Exposure::Plugins => "the plugins of Keela".to_owned(),
            Exposure::Records => "what Keela remembers of its changes".to_owned(),
            Exposure::Agreements => "what you agreed to".to_owned(),
            Exposure::Programs(folder) => format!("a program in {}", quoted(&shown(folder))),
        })
        .collect();

    if what.len() > MOST_REASONS {
        what.truncate(MOST_REASONS - 1);
        what.push("more".to_owned());
    }

    let last = what.pop().unwrap_or_default();

    let what = match &*what {
        [] => last,
        [first] => format!("{first} and {last}"),
        all => format!("{}, and {last}", all.join(", ")),
    };

    printable(&format!("run anything as you, because it can change {what}"))
}

/// The targets that a program can ask, and first those around which anything can run.
fn by_danger<'p>(
    permissions: &'p Permissions,
    grants: &[&Grant],
    is_exposed: impl Fn(&str) -> bool,
) -> Vec<&'p String> {
    let mut targets: Vec<_> = permissions.ask.iter().collect();

    targets.sort_by_key(|target| {
        let runs = |grant: &&Grant| grant.target == **target && grant.runs_commands();

        !is_exposed(target) && !grants.iter().any(runs)
    });

    targets
}

/// What agents may do on a target in a folder, with the most dangerous first.
fn about<'g>(target: &str, grants: impl Iterator<Item = &'g Grant>, folder: &str) -> Vec<String> {
    let mut found: Vec<(&Grant, Vec<&str>)> = Vec::new();

    for grant in grants.filter(|grant| grant.target == target) {
        let is_same = |(other, _): &&mut (&Grant, _)| {
            // The others have a line of their own, because more is to say about them.
            !grant.is_for_others()
                && !other.is_for_others()
                && **other == Grant { agent: other.agent.clone(), ..grant.clone() }
        };

        match found.iter_mut().find(is_same) {
            Some((_, names)) if names.contains(&grant.agent.as_str()) => {}
            Some((_, names)) => names.push(&grant.agent),
            None => found.push((grant, vec![&grant.agent])),
        }
    }

    found.sort_by_key(|(grant, _)| {
        (!grant.runs_commands(), grant.powers.is_empty(), grant.not_held.is_empty())
    });

    found.iter().flat_map(|(grant, names)| lines_of(grant, names, folder)).collect()
}

fn lines_of(grant: &Grant, names: &[&str], folder: &str) -> Vec<String> {
    let Grant { not_held, left_out, .. } = grant;
    let does = grant.does(folder);

    let mut lines = vec![if grant.is_for_others() {
        format!("an agent made while it runs: {does}, at any cost")
    } else {
        format!("{}: {does}", names.join(", "))
    }];

    for (what, gaps) in
        [("limits", &grant.is_limited()), ("not held", not_held), ("left out", left_out)]
    {
        if !gaps.is_empty() {
            lines.push(format!("  {what}: {}", gaps.join(", ")));
        }
    }

    lines.iter().map(|line| printable(line)).collect()
}

/// What somebody should know about the end of the list, and nobody should learn later.
pub fn warnings<'g>(
    permissions: &Permissions,
    mut agents: impl Iterator<Item = &'g Grant>,
    is_exposed: bool,
) -> Vec<&'static str> {
    let runs = is_exposed || !permissions.run.is_empty() || agents.any(Grant::runs_commands);

    let asks = !permissions.ask.is_empty();

    [(runs, COMMANDS), (asks, AGENTS)]
        .into_iter()
        .filter_map(|(is_needed, warning)| is_needed.then_some(warning))
        .collect()
}

/// What a program asks for wherever it runs, for people.
pub fn list(permissions: &Permissions) -> Vec<Line> {
    let grants: Vec<_> = permissions.agents.iter().flatten().collect();

    let agents = by_danger(permissions, &grants, |_| false).into_iter().map(|target| Line {
        text: format!("ask `{target}`, with the account and money of whoever runs it"),
        inside: about(target, grants.iter().copied(), "the folder where it runs"),
    });

    let places = permissions.list().map(|(what, path)| Line {
        text: printable(&format!("{what} {}", quoted(path))),
        inside: Vec::new(),
    });

    agents.chain(places).collect()
}

/// Everything about agents that an answer is about: which plugin and program do the work, and what limits
/// each agent.
fn agreed_agents(permissions: &Permissions, agents: &Agents, chosen: &[&Grant]) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();

    for target in &permissions.ask {
        parts.push(target.as_bytes().to_vec());

        if let Some(Ok(Here { installed, program })) = agents.of(target) {
            parts.push(installed.sha256.as_bytes().to_vec());
            parts.push(program.as_os_str().as_encoded_bytes().to_vec());
        }
    }

    for grant in chosen {
        parts.push(format!("{grant:?}").into_bytes());
    }

    parts
}

/// Everything an answer is about: the program, the folder its paths begin in, what they allow, and
/// where they lead. It holds the bytes of each path, because two can look the same.
fn agreement(file: &Path, folder: &Path, asked: &[Asked], origins: &[Origin]) -> Vec<u8> {
    let bytes = |path: &Path| path.as_os_str().as_encoded_bytes().to_vec();

    let mut parts = vec![bytes(file), bytes(folder)];

    for Asked { what, path, real, .. } in asked {
        parts.push(what.as_bytes().to_vec());
        parts.push(path.as_bytes().to_vec());
        parts.push(real.as_ref().map(|real| bytes(real)).unwrap_or_default());
    }

    for Origin { shown, sha256 } in origins {
        parts.push(shown.as_bytes().to_vec());
        parts.push(sha256.as_bytes().to_vec());
    }

    together(&parts)
}

/// The length before each part keeps two different rows of parts from looking the same.
fn together(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.iter().flat_map(|part| [&part.len().to_le_bytes()[..], part].concat()).collect()
}

fn is_yes(name: &str, lines: &[Line], warnings: &[&str], origins: &[Origin]) -> io::Result<bool> {
    let mut out = anstream::stderr();

    writeln!(out, "{name} wants to")?;

    for line in lines {
        writeln!(out, "{line}")?;
    }

    for warning in warnings {
        writeln!(out, "{warning}")?;
    }

    for origin in origins {
        writeln!(out, "The same goes for the code of {}.", origin.shown)?;
    }

    is_agreed(&mut out, "Allow this?")
}

/// Makes sure that the user trusts a program that nothing holds back.
pub fn trust(file: &Path, sha256: &str) -> Result<(), String> {
    let name = printable(&file.display().to_string());

    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(format!(
            "{name} would run with your rights. Nobody is here to agree, so add `--allow` if you trust it"
        ));
    }

    let mut out = anstream::stderr();

    let asked = writeln!(out, "{name} is a program that can do everything that you can.")
        .and_then(|()| writeln!(out, "Keela runs it for setups, and does not lock it in."))
        .and_then(|()| writeln!(out, "  sha256 {sha256}"))
        .and_then(|()| is_agreed(&mut out, "Trust and install it?"));

    match asked {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{name} is not installed, because you did not agree")),
        Err(error) => Err(format!("cannot ask about {name}: {error}")),
    }
}

/// What an agent gets of the environment beside what every agent gets.
fn environment(description: &Description) -> Option<String> {
    let variables = &description.asks.as_ref()?.variables;
    let names: Vec<_> = variables.iter().map(|name| format!("`{name}`")).collect();

    let what = match names.len() {
        0 => return None,
        1 => "variable",
        _ => "variables",
    };

    // Nobody but the plugin says what they are for.
    Some(format!("the {what} {} from your environment", names.join(", ")))
}

/// What a plugin says about giving work to its agent, for people. They have to know it before a program asks one,
/// because nobody but the plugin says it.
pub fn asked_agent(description: &Description) -> Vec<String> {
    let Some(asks) = &description.asks else {
        return Vec::new();
    };

    let Asks { program, only_reads, stays_inside, .. } = asks;
    let says = |is_said: bool| if is_said { "says" } else { "does not say" };

    let (held, loose) = (asks.held(), asks.loose());

    let holds = match (held.is_empty(), loose.is_empty()) {
        (true, true) => "says that the agent holds no limit".to_owned(),
        (true, false) => format!("says that the agent does not hold {}", loose.join(", ")),
        (false, true) => format!("says that the agent holds {}", held.join(", ")),

        (false, false) => {
            format!("says that the agent holds {}, and not {}", held.join(", "), loose.join(", "))
        }
    };

    let mut said = vec![
        format!("starts `{program}` when a program asks its agent"),
        holds,
        format!("{} that the agent only reads until its `allow` says more", says(*only_reads)),
        format!("{} that the agent reads nothing outside of the folder", says(*stays_inside)),
    ];

    said.extend(environment(description).map(|variables| format!("gives its agent {variables}")));
    said
}

/// What is different about it with another plugin.
pub fn asked_otherwise(new: &Description, old: &Description) -> Vec<String> {
    let (new, old) = (asked_agent(new), asked_agent(old));

    if new.is_empty() && !old.is_empty() {
        return vec!["No program can ask its agent any more.".to_owned()];
    }

    let before = old.iter().map(Some).chain(std::iter::repeat(None));

    let changes = new.iter().zip(before).filter(|(new, old)| Some(*new) != *old);

    changes
        .map(|(new, old)| match old {
            Some(old) => format!("It {new}. The other one {old}."),
            None => format!("It {new}."),
        })
        .collect()
}

/// Whether another plugin may take the place of one for the same target.
pub fn replace(new: &Description, old: &Description) -> bool {
    let Description { name, title, version, .. } = old;

    let mut out = anstream::stderr();

    let more: Vec<_> = new
        .programs
        .iter()
        .filter(|program| !old.programs.contains(program))
        .map(String::as_str)
        .collect();

    writeln!(
        out,
        "It is {} {}, and it replaces {title} {version} for `{name}`.",
        new.title, new.version
    )
    .and_then(|()| {
        if more.is_empty() {
            return Ok(());
        }

        writeln!(out, "It can also show you commands of {}.", more.join(", "))
    })
    .and_then(|()| {
        let changes = asked_otherwise(new, old);

        changes.iter().try_for_each(|change| writeln!(out, "{}", printable(change)))?;

        if changes.is_empty() || new.asks.is_none() { Ok(()) } else { writeln!(out, "{UNTESTED}.") }
    })
    .and_then(|()| is_agreed(&mut out, "Replace it?"))
    .unwrap_or(false)
}

/// Whether somebody looked at what could be secret, and wants to go on. `None` means
/// that nobody could be asked.
pub fn review(suspects: &[Suspect]) -> Option<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }

    let mut out = anstream::stderr();

    let agreed = writeln!(out, "Some text looks like a secret:")
        .and_then(|()| {
            export::lines(suspects).iter().try_for_each(|line| writeln!(out, "  {line}"))
        })
        .and_then(|()| is_agreed(&mut out, "Write it anyway?"));

    Some(agreed.unwrap_or(false))
}

/// Shows something and asks about it. `None` means that nobody could be asked.
pub fn change(shown: &str, question: &str) -> Option<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }

    let mut out = anstream::stderr();
    let agreed = write!(out, "{shown}").and_then(|()| is_agreed(&mut out, question));

    Some(agreed.unwrap_or(false))
}

/// Asks one question. Everything but a clear yes is a no.
fn is_agreed(out: &mut impl Write, question: &str) -> io::Result<bool> {
    write!(out, "{question} [y/N] ")?;

    out.flush()?;

    let mut answer = String::new();

    // The end of the input leaves the cursor behind the question.
    if io::stdin().read_line(&mut answer)? == 0 {
        writeln!(out)?;
    }

    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}
