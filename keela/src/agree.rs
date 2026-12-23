//! Asks the user before a program may do something outside of itself.

use std::io::{self, IsTerminal, Write};
use std::path::Path;

use keela_host::{Cache, Permissions, printable};

/// Makes sure that the user agreed to what a program asks for, or says why it cannot run.
pub fn ask(file: &Path, permissions: &Permissions) -> Result<(), String> {
    if permissions.is_empty() {
        return Ok(());
    }

    let name = printable(&file.display().to_string());
    let lines: Vec<_> = permissions.lines().iter().map(|line| printable(line)).collect();

    let what = agreement(file, permissions).map_err(|error| {
        format!("cannot find out where {name} is: {error}. Run it with `--allow` to agree anyway")
    })?;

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

    if !is_yes(&name, &lines).map_err(|error| format!("cannot ask about {name}: {error}"))? {
        return Err(format!("{name} did not run, because you did not agree"));
    }

    if let Some(cache) = cache {
        cache.agree(&what);
    }

    Ok(())
}

/// Everything an answer is about: the program, the folder its paths begin in, and where they lead.
fn agreement(file: &Path, permissions: &Permissions) -> io::Result<Vec<u8>> {
    let folder = std::env::current_dir()?.canonicalize()?;
    let about = (file.canonicalize()?, folder, permissions, permissions.lines());

    Ok(serde_json::to_vec(&about)?)
}

fn is_yes(name: &str, lines: &[String]) -> io::Result<bool> {
    let mut out = anstream::stderr();

    writeln!(out, "{name} wants to")?;

    for line in lines {
        writeln!(out, "  {line}")?;
    }

    write!(out, "Allow this? [y/N] ")?;
    out.flush()?;

    let mut answer = String::new();

    io::stdin().read_line(&mut answer)?;

    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}
