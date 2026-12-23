mod check;
mod fmt;
mod report;
mod snippet;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use report::Report;

/// The language to define, script and share AI agents.
#[derive(Parser)]
// A fixed name keeps the usage line the same on Windows, where the file is keela.exe.
#[command(name = "keela", bin_name = "keela", version, arg_required_else_help = true)]
struct Cli {
    /// Print the result as JSON.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Find the mistakes in a program, without running it.
    #[command(after_help = "\
Examples:
  keela check                  Check main.keela and the files it uses
  keela check team/main.keela  Check another program
  keela check --json           Give the mistakes to another tool")]
    Check {
        /// The file that begins the program.
        #[arg(default_value = "main.keela")]
        file: PathBuf,
    },

    /// Lay out source files in the one style of Keela.
    ///
    /// In a folder, hidden folders and links are left alone.
    #[command(after_help = "\
Examples:
  keela fmt              Format every Keela file in this folder and below
  keela fmt main.keela   Format one file
  keela fmt --check      Change nothing, and list the files that are not formatted")]
    Fmt {
        /// Files, and folders to look through.
        #[arg(default_value = ".")]
        paths: Vec<PathBuf>,

        /// Change nothing, and fail when a file is not formatted.
        #[arg(long)]
        check: bool,
    },

    /// Show the installed version.
    Version,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    let report = match cli.command {
        Command::Check { file } => check::run(&file),
        Command::Fmt { paths, check } => fmt::run(&paths, check),
        Command::Version => Report::version(),
    };

    // Whoever reads the result may stop early, as `head` does, and that is no failure.
    if cli.json {
        let _ = writeln!(std::io::stdout(), "{}", report.json());
    } else {
        let _ = write!(anstream::stdout(), "{}", report.result());
        let _ = write!(anstream::stderr(), "{}", report.failures());
    }

    report.exit_code()
}
