//! Shows the help in the look of everything else, with the commands in groups.

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use clap::error::ErrorKind;
use terminal_size::{Width, terminal_size};

use crate::look::{self, ACCENT, BANNER, BOLD, DIM};

/// The commands by what somebody wants to do. A test compares them with those that there are.
const GROUPS: [(&str, &[&str]); 4] = [
    ("Set Up Agents", &["plan", "apply", "remove", "export"]),
    ("Write Keela", &["check", "fmt", "explain", "run", "build"]),
    ("Connect", &["target", "import", "secret", "folder"]),
    ("About Keela", &["version", "help"]),
];

/// The titles that clap writes above a list.
const HEADS: [&str; 4] = ["Arguments", "Commands", "Options", "Examples"];

/// Shows what clap has to say: a help, a version, or what is wrong with a command.
pub fn show(asked: &clap::Error) -> ExitCode {
    let is_help = matches!(
        asked.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );

    let text = asked.render().to_string();
    let code = u8::try_from(asked.exit_code()).unwrap_or(1);

    let is_error = asked.use_stderr();

    let is_terminal =
        if is_error { io::stderr().is_terminal() } else { io::stdout().is_terminal() };

    let text = match asked.kind() {
        ErrorKind::DisplayVersion => text,
        _ if is_help && is_first(&text) => first(&text, is_terminal && has_room()),
        _ if is_help => styled(&text),
        _ => wrong(&text),
    };

    // Nothing more can be done when nobody reads it.
    let _ = if is_error {
        write!(anstream::stderr(), "{text}")
    } else {
        write!(anstream::stdout(), "{text}")
    };

    ExitCode::from(code)
}

/// Whether this is the help of Keela itself, and not of one command.
fn is_first(text: &str) -> bool {
    text.lines().any(|line| line == "Usage: keela [OPTIONS] <COMMAND>")
}

fn has_room() -> bool {
    let needed = BANNER.lines().map(|row| row.chars().count()).max().unwrap_or_default();

    terminal_size().is_none_or(|(Width(width), _)| usize::from(width) >= needed)
}

/// The help of Keela itself.
fn first(text: &str, has_banner: bool) -> String {
    let about = text.lines().next().unwrap_or_default();

    let banner = if has_banner { format!("{ACCENT}{BANNER}{ACCENT:#}") } else { String::new() };

    let usage = look::title("Usage") + "keela <command> [options]";

    let groups = GROUPS.iter().map(|(head, commands)| {
        let lines = commands.iter().filter_map(|command| {
            text.lines().find(|line| line.split_whitespace().next() == Some(command))
        });

        look::title(head) + &lines.map(|line| named(line) + "\n").collect::<String>()
    });

    let more = "See the options of a command with `keela <command> --help`.".to_owned();

    // The first line of the banner would begin behind the prompt of some terminals.
    let above = if has_banner { "\n" } else { "" };

    above.to_owned()
        + &look::groups(
            [banner, about.to_owned(), usage].into_iter().chain(groups).chain([look::code(&more)]),
        )
}

/// A command in bold, with what it does.
fn named(line: &str) -> String {
    let name = line.split_whitespace().next().unwrap_or_default();

    line.replacen(name, &format!("{BOLD}{name}{BOLD:#}"), 1)
}

/// The help of one command.
fn styled(text: &str) -> String {
    let lines = text.lines().map(|line| {
        if let Some(usage) = line.strip_prefix("Usage: ") {
            return look::title("Usage") + usage + "\n";
        }

        match line.strip_suffix(':').filter(|head| HEADS.contains(head)) {
            Some(head) => look::title(head),
            None => format!("{line}\n"),
        }
    });

    lines.collect()
}

/// What is wrong with a command, first of all in bold.
fn wrong(text: &str) -> String {
    let lines = text.lines().map(|line| {
        if let Some(what) = line.strip_prefix("error: ") {
            return format!(
                "{BOLD}{}.{BOLD:#}\n",
                crate::agree::sentence(what.trim_end_matches(':'))
            );
        }

        if let Some(tip) = line.trim_start().strip_prefix("tip: ") {
            return format!("{}.\n", crate::agree::sentence(tip));
        }

        if let Some(usage) = line.strip_prefix("Usage: ") {
            return format!("{DIM}Usage: {usage}{DIM:#}\n");
        }

        format!("{line}\n")
    });

    lines.collect()
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn every_command_is_in_one_group() {
        let command = crate::Cli::command();
        let mut there: Vec<_> = command.get_subcommands().map(clap::Command::get_name).collect();

        let mut grouped: Vec<_> =
            GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();

        there.push("help");
        there.sort_unstable();
        grouped.sort_unstable();

        assert_eq!(there, grouped);
    }
}
