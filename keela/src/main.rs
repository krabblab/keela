use clap::{Parser, Subcommand};

/// Define, share, apply, and script AI agents.
#[derive(Parser)]
#[command(name = "keela", version, arg_required_else_help = true)]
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
