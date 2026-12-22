use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// The language to define, script and share AI agents.
#[derive(Parser)]
// A fixed name keeps the usage line the same on Windows, where the file is keela.exe.
#[command(name = "keela", bin_name = "keela", version, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the installed version.
    Version,
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Version => print_line(&format!("keela {}", env!("CARGO_PKG_VERSION"))),
    }
}

/// Prints one line, without the panic that `println!` raises when the output is closed.
fn print_line(text: &str) -> ExitCode {
    match writeln!(io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,

        // A reader that closed the pipe has all it wanted, as with `keela version | head -0`.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => ExitCode::SUCCESS,

        Err(error) => {
            // Nothing more can be done when this fails too.
            let _ = writeln!(io::stderr(), "keela: {error}");

            ExitCode::FAILURE
        }
    }
}
