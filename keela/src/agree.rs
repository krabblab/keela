//! Asks the user before a program may do something outside of itself.

use std::io::{self, IsTerminal, Write};
use std::path::{Component, Path};

use keela_host::{Asked, Cache, Permissions, printable, working_folder};
use keela_target::{Description, Lock, Suspect};

use crate::export;
use crate::look::{self, ACCENT, Branch, DIM};

/// What everybody should know who lets a program run commands.
pub const COMMANDS: &str =
    "A command can do everything that you can, also what is not in this list.";

/// Code of others that is a part of a program.
pub struct Origin {
    /// Where it comes from, for people.
    pub shown: String,
    /// What it is. Somebody can change the checksum in a project, and then the same place has other code.
    pub sha256: String,
}

/// Makes sure that the user agreed to what a program asks for, or says why it cannot run. The code of others
/// that is a part of it may do the same, so another version of that needs another answer.
pub fn ask(file: &Path, permissions: &Permissions, origins: &[Origin]) -> Result<(), String> {
    if permissions.is_empty() {
        return Ok(());
    }

    let name = printable(&file.display().to_string());

    let lost = |error: io::Error| {
        format!("cannot find {name} or this folder any more, to ask what it may do: {error}")
    };

    let folder = working_folder().map_err(lost)?;
    let asked = permissions.asked(&folder);
    let lines: Vec<_> = asked.iter().map(|asked| printable(&line(asked, &folder))).collect();
    let what = agreement(&file.canonicalize().map_err(lost)?, &folder, &asked, origins);

    let cache = Cache::open();

    if cache.as_ref().is_some_and(|cache| cache.is_agreed(&what)) {
        return Ok(());
    }

    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(format!(
            "{name} wants to {}. Nobody is here to agree, so run it with `--allow` if that is right",
            lines.join(", ")
        ));
    }

    // The list ends where a command begins, and nobody should learn that later.
    let warning = (!permissions.run.is_empty()).then_some(COMMANDS);

    if !is_yes(&name, &lines, warning, origins)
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

    // One in its name would end the path early, and the rest would look like Keela's own words.
    let shown = |real: &Path| real.display().to_string().replace('`', "\u{fffd}");

    match real {
        Ok(real) if real == folder => format!("{what} everything in `{}`", shown(real)),

        Ok(real) if climbs || real != written => {
            format!("{what} `{path}`, which is `{}`", shown(real))
        }

        Ok(_) => format!("{what} `{path}`"),
        Err(_) => format!("{what} `{path}`, which cannot be found"),
    }
}

/// What a program asks for wherever it runs, for people.
pub fn list(permissions: &Permissions) -> Vec<String> {
    permissions.list().map(|(what, path)| printable(&format!("{what} `{path}`"))).collect()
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

    // The length before each part keeps two different rows of parts from looking the same.
    parts.iter().flat_map(|part| [&part.len().to_le_bytes()[..], part].concat()).collect()
}

/// The same text with a capital letter at its beginning.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();

    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + letters.as_str()
    })
}

fn is_yes(
    name: &str,
    lines: &[String],
    warning: Option<&str>,
    origins: &[Origin],
) -> io::Result<bool> {
    let mut out = anstream::stderr();

    let list: Vec<_> = lines.iter().map(|line| Branch::new(sentence(line))).collect();
    let mut notes: Vec<_> = warning.map(str::to_owned).into_iter().collect();

    for origin in origins {
        notes.push(format!("The same goes for the code of {}.", origin.shown));
    }

    let list = look::listing(&format!("What {name} May Do"), &list);

    writeln!(out, "{}", look::groups([list, notes.join("\n")]))?;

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
        .and_then(|()| writeln!(out, "{DIM}sha256 {sha256}{DIM:#}\n"))
        .and_then(|()| is_agreed(&mut out, "Trust and install it?"));

    match asked {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{name} is not installed, because you did not agree")),
        Err(error) => Err(format!("cannot ask about {name}: {error}")),
    }
}

fn given(variables: &[String]) -> Option<String> {
    let names: Vec<_> = variables.iter().map(|name| format!("`{name}`")).collect();

    let what = match names.len() {
        0 => return None,
        1 => "variable",
        _ => "variables",
    };

    // Nobody but the plugin says what they are for.
    Some(format!("the {what} {} from your environment", names.join(", ")))
}

/// What Keela can download for a plugin, which commands of its program it can run, and what it locks, for people. They
/// see it when they install the plugin.
pub fn run_by_keela(description: &Description) -> Vec<String> {
    let steps = description.takes.iter().flat_map(|takes| {
        takes.steps.iter().map(move |step| {
            let lines: Vec<_> =
                step.lines(&takes.program).iter().map(|line| format!("`{line}`")).collect();

            format!("lets Keela run {} {}", lines.join(" and "), step.does.purpose())
        })
    });

    let variables = description.takes.as_ref().map_or(&[][..], |takes| &takes.variables);

    let given = given(variables).map(|variables| format!("gives its program {variables}"));

    let locks = description.locks.iter().map(|Lock { path, lock, .. }| {
        format!("lets Keela hold the lock `{lock}` while it changes `{path}`")
    });

    let by_hand = description.by_hand.iter().map(|by_hand| {
        format!(
            "shows you `{}` when there is no `{}`, and Keela never runs it",
            by_hand.command(cfg!(windows)),
            by_hand.program
        )
    });

    installing(description).chain(by_hand).chain(steps).chain(given).chain(locks).collect()
}

/// Where its program comes from, for people.
fn installing(description: &Description) -> impl Iterator<Item = String> {
    fn quoted<'n>(names: impl IntoIterator<Item = &'n str>) -> String {
        names.into_iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
    }

    // Keela downloads in no other way, so the scheme says nothing.
    fn brief(address: &str) -> &str {
        address.strip_prefix("https://").unwrap_or(address).trim_end_matches('/')
    }

    description.install.iter().flat_map(|install| {
        let commands = quoted(install.commands.iter().map(|command| &*command.name));
        let others = quoted(install.others());

        let on = if others.is_empty() {
            String::new()
        } else {
            format!(", also when that leads to {others}")
        };

        let node = install.needs.as_ref().map(|needs| {
            format!(
                "lets Keela run `node --version`, because it needs Node.js {} or newer",
                needs.node
            )
        });

        [
            format!(
                "lets Keela download {commands} from {}{on}, for a setup that names a version",
                quoted(install.sources().into_iter().map(brief))
            ),
            format!(
                "lets Keela run `{} {}` to ask for its version",
                install.program,
                install.version.join(" ")
            ),
        ]
        .into_iter()
        .chain(node)
    })
}

/// What Keela can do for a plugin, and could not for the one before.
pub fn run_otherwise(new: &Description, old: &Description) -> Vec<String> {
    let before = run_by_keela(old);

    let more = run_by_keela(new).into_iter().filter(|line| !before.contains(line));

    more.map(|line| format!("It {line}.")).collect()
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
        let more = run_otherwise(new, old);

        more.iter().try_for_each(|line| writeln!(out, "{}", printable(line)))
    })
    .and_then(|()| writeln!(out))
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

    let list: Vec<_> = export::lines(suspects).into_iter().map(Branch::new).collect();

    let agreed = writeln!(out, "{}", look::listing("Text That Looks Like A Secret", &list))
        .and_then(|()| is_agreed(&mut out, "Write it anyway?"));

    Some(agreed.unwrap_or(false))
}

/// Shows something and asks about it. `None` means that nobody could be asked.
pub fn change(shown: &str, question: &str) -> Option<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }

    let mut out = anstream::stderr();
    let space = if shown.is_empty() { "" } else { "\n" };

    let agreed = write!(out, "{shown}{space}").and_then(|()| is_agreed(&mut out, question));

    Some(agreed.unwrap_or(false))
}

/// Asks one question. Everything but a clear yes is a no.
fn is_agreed(out: &mut impl Write, question: &str) -> io::Result<bool> {
    // The answer has a line of its own, below a question that stands alone.
    write!(out, "{question} {DIM}[y/N]{DIM:#}\n{ACCENT}›{ACCENT:#} ")?;

    out.flush()?;

    let mut answer = String::new();

    // The end of the input leaves the cursor behind the question.
    if io::stdin().read_line(&mut answer)? == 0 {
        writeln!(out)?;
    }

    writeln!(out)?;

    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}
