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

fn main() {
    match Cli::parse().command {
        Command::Version => println!("keela {}", env!("CARGO_PKG_VERSION")),
    }
}
