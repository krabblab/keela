mod agree;
mod apply;
mod build;
mod check;
mod explain;
mod export;
mod fmt;
mod folder;
mod generate;
mod help;
mod import;
mod install;
mod look;
mod plan;
mod report;
mod run;
mod secret;
mod shipped;
mod snippet;
mod take;
mod target;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use keela_host::SYSTEMS;

use report::Report;

/// The language to declare, install and ship AI agents.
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
    /// Make one executable from a program, or the files of a setup.
    ///
    /// An executable needs nothing else on the computer that runs it, neither Keela nor any other tool,
    /// and it may do what the program lists in `allow`. A file without `main` that offers a setup
    /// gives the files that its targets read, in a folder of their own.
    #[command(after_help = "\
Examples:
  keela build                          Build main.keela into main
  keela build tasks/clean.keela        Build another program into clean
  keela build --output bin/clean       Choose the name and the folder
  keela build --system windows-x86_64  Build for another system
  keela build team.keela               Build the files of a setup into build/
  keela build team.keela --home        Build them for all projects of a person")]
    Build {
        /// The file that begins the program, or has the setup.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// Where the executable goes, instead of the name of the program, or the folder for the files
        /// of a setup, instead of `build`.
        #[arg(long, short, value_name = "PATH")]
        output: Option<PathBuf>,

        /// The system that it is for, instead of this one.
        #[arg(long, value_parser = PossibleValuesParser::new(SYSTEMS.map(|system| system.name)))]
        system: Option<String>,

        /// Build the setup for this target, whatever it is for.
        #[arg(long, value_name = "NAME", conflicts_with = "system")]
        target: Option<String>,

        /// Build what a person has for all projects, instead of what one project has.
        #[arg(long, conflicts_with = "system")]
        home: bool,
    },

    /// Show what a setup would change, and change nothing.
    ///
    /// It compares the setup with the files that its targets read in this folder, or in your home folder.
    /// It lists what would be added, changed, and removed, what could run then, and which of it gets
    /// each secret. What somebody changed since Keela wrote it is there with the lines that differ. The value
    /// of a secret comes from the environment variable with its name, or from your password manager.
    #[command(after_help = "\
Examples:
  keela plan                       Compare main.keela with this folder
  keela plan team.keela --home     Compare it with what you have for all projects
  keela plan --target paper        Plan everything in the setup for one target
  keela plan --check               End with 4 when anything is not as the setup says
  keela plan --output team.plan    Keep the plan, to apply exactly that later")]
    Plan {
        /// The file that has the setup.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// Plan the setup for this target alone, whatever it is for.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,

        /// Plan for all projects of a person, instead of this folder.
        #[arg(long)]
        home: bool,

        /// Overwrite this part, although somebody changed it since Keela wrote it. `keela plan` shows its
        /// name. Can be there several times.
        #[arg(long, value_name = "NAME")]
        overwrite: Vec<String>,

        #[command(flatten)]
        programs: Programs,

        /// End with the exit code 4 when anything here is not what the setup says, also an edit that stays.
        #[arg(long)]
        check: bool,

        /// Show the commands that are left to you, also when nothing changes. Keela runs none of them.
        #[arg(long)]
        commands: bool,

        /// Keep the plan in this file. It has no value of a secret.
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// Give a setup to its agents, after you agree.
    ///
    /// It shows the same as `keela plan`, asks, and does all of it or nothing. It asks once more before
    /// anything new can run. What you wrote yourself is never changed, and what you changed since Keela
    /// wrote it stays until you choose otherwise.
    #[command(after_help = "\
Examples:
  keela apply                      Give main.keela to the agents of this folder
  keela apply team.keela --home    Give it to your agents, for all projects
  keela apply --plan team.plan     Do exactly what a saved plan says
  keela apply --yes --allow        Ask nothing, for scripts that you trust")]
    Apply {
        /// The file that has the setup.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// Apply the setup for this target alone, whatever it is for.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,

        /// Apply it for all projects of a person, instead of this folder.
        #[arg(long)]
        home: bool,

        /// Overwrite this part, although somebody changed it since Keela wrote it. `keela plan` shows its
        /// name. Can be there several times.
        #[arg(long, value_name = "NAME")]
        overwrite: Vec<String>,

        #[command(flatten)]
        programs: Programs,

        /// Do a plan that `keela plan --output` kept, when everything is still the same.
        #[arg(long, value_name = "FILE", conflicts_with_all = ["file", "target", "home", "overwrite", "replace", "files_only"])]
        plan: Option<PathBuf>,

        /// Agree to the changes without a question.
        #[arg(long, short)]
        yes: bool,

        /// Agree to everything that can run then, without a question.
        #[arg(long)]
        allow: bool,

        /// Agree to install programs without a question. `keela plan` shows which.
        #[arg(long)]
        install: bool,
    },

    /// Take a setup away again, and leave everything else.
    ///
    /// It removes what Keela wrote for this setup, and asks about what somebody changed since. The
    /// file of the setup can be gone already.
    Remove {
        /// The file that has the setup.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// Remove it from this target alone.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,

        /// Remove it from what a person has for all projects, instead of this folder.
        #[arg(long)]
        home: bool,

        /// Remove this part, too, although somebody changed it since Keela wrote it. The question
        /// shows its name. Can be there several times.
        #[arg(long, value_name = "NAME")]
        overwrite: Vec<String>,

        /// Agree to the changes without a question.
        #[arg(long, short)]
        yes: bool,
    },

    /// Write the setup that you have as Keela source.
    ///
    /// The secrets are not in it. It reads the files of a target in this project, or in your home folder, and changes none of them.
    #[command(after_help = "\
Examples:
  keela export krabb                         Write the setup of this project into krabb.keela
  keela export krabb --home                  Write what you have for all projects
  keela export krabb --output mine.keela     Choose the name of the file")]
    Export {
        /// The target that has the setup. Its plugin has to be installed.
        target: String,

        /// Read what you have for all projects, instead of what this project has.
        #[arg(long)]
        home: bool,

        /// Where the source goes, instead of a file with the name of the target.
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,

        /// Write it although some text looks like a secret, because you looked at it.
        #[arg(long)]
        reviewed: bool,
    },

    /// Find the mistakes in a program, without running it.
    #[command(after_help = "\
Examples:
  keela check                  Check main.keela and the files it uses
  keela check team/main.keela  Check another program
  keela check --target krabb   Check a setup as if it were for this target
  keela check --json           Give the mistakes to another tool")]
    Check {
        /// The file that begins the program.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// Compare everything with this one, also what is for others. Every target that the source
        /// names still needs its plugin.
        #[arg(long, value_name = "NAME")]
        target: Option<String>,
    },

    /// Say what can stand in an agent and everything around it.
    #[command(after_help = "\
Examples:
  keela explain              List what there is
  keela explain agent        Show every field of an agent
  keela explain agent.tools  Show one field, and what it takes")]
    Explain {
        /// A kind of block, or one of its fields.
        #[arg(value_name = "NAME", value_parser = explain::name)]
        name: Option<String>,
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

    /// Run a program.
    ///
    /// It begins with `fn main()`. What it prints goes to standard output. Before it may use files,
    /// Keela shows which ones and asks.
    #[command(after_help = "\
Examples:
  keela run                    Run main.keela
  keela run tasks/clean.keela  Run another program
  keela run --memory 4000      Let its values take up to 4 GB
  keela run --allow            Agree to what it asks for, as in a script")]
    Run {
        /// The file that begins the program.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// How much memory its values may take, in MB.
        #[arg(long, value_name = "MB", default_value_t = 1000)]
        #[arg(value_parser = clap::value_parser!(u32).range(1..=1_000_000))]
        memory: u32,

        /// Let the program do what its `allow` lists, without asking.
        #[arg(long)]
        allow: bool,
    },

    /// Bring in setups from other Git repositories.
    ///
    /// No other command fetches anything. They work with what this brought, and compare it with the
    /// checksum in `keela.lock` each time. Nothing from a repository runs here.
    Import {
        #[command(subcommand)]
        command: ImportCommand,
    },

    /// Work with target plugins.
    Target {
        #[command(subcommand)]
        command: TargetCommand,
    },

    /// Take secrets from a password manager.
    ///
    /// A setup only has the name of a secret. This says where its value is, on this computer and for you alone.
    /// Keela notes the place and never the value. An environment variable with the same name comes first.
    Secret {
        #[command(subcommand)]
        command: SecretCommand,
    },

    /// Say that a folder of an agent is somewhere else.
    ///
    /// Keela writes through no link, because a link can come from somebody else. This says for your home, on this
    /// computer, where a folder such as `.claude` really is, as in a repository with your settings.
    Folder {
        #[command(subcommand)]
        command: FolderCommand,
    },

    /// Show the installed version.
    Version,
}

#[derive(Subcommand)]
enum FolderCommand {
    /// Name the real folder. Keela only notes it, and moves nothing.
    #[command(after_help = "\
Examples:
  keela folder add .claude ~/dotfiles/claude")]
    Add {
        /// Its usual path in your home, such as `.claude`.
        #[arg(value_name = "FOLDER")]
        folder: String,

        /// The folder that its agent really uses.
        #[arg(value_name = "PATH")]
        path: PathBuf,
    },

    /// Show the folders that are somewhere else.
    List,

    /// Take a folder in its usual place again. Everything stays where it is.
    Remove {
        /// Its usual path in your home.
        #[arg(value_name = "FOLDER")]
        folder: String,
    },
}

#[derive(Subcommand)]
enum SecretCommand {
    /// Say where the value of a secret is, and try to read it once.
    ///
    /// Keela starts the tool that the password manager has for the command line, so it has to be installed and
    /// signed in. Nothing shows the value.
    #[command(after_help = "\
Examples:
  keela secret add TICKETS_TOKEN op://Work/Tickets/token
  keela secret add TICKETS_TOKEN bitwarden://7ac9cae8-5067-4faf-b6ab-acfd00e2c328
  keela secret add TICKETS_TOKEN pass://work/tickets")]
    Add {
        /// Its name in a setup, as in `secret(\"TICKETS_TOKEN\")`.
        #[arg(value_name = "NAME")]
        name: String,

        /// The place in 1Password, Bitwarden, or pass.
        #[arg(value_name = "PLACE")]
        place: String,
    },

    /// Show which secrets come from a password manager, and from where.
    List,

    /// Forget where a secret is. Your password manager keeps it.
    Remove {
        /// Its name in a setup.
        #[arg(value_name = "NAME")]
        name: String,
    },
}

#[derive(Subcommand)]
enum ImportCommand {
    /// Add a repository to a project, at one commit.
    ///
    /// It looks up which commit a branch or a tag stands for, fetches its files, writes an `import` with the
    /// whole ID into the source, and keeps their checksum in `keela.lock`. A server that asks for a login gets
    /// the one that Git has saved for it.
    #[command(after_help = "\
Examples:
  keela import add https://github.com/ada/setup                   Take what it has now
  keela import add https://github.com/ada/setup --revision v1.2   Take a tag, a branch, or a commit
  keela import add ssh://git@github.com/ada/setup --name ada      Choose what stands before its files
  keela import add https://github.com/ada/work --folder setups/review   Take only this folder")]
    Add {
        /// The address of the repository, with `https://` or `ssh://`.
        #[arg(value_name = "ADDRESS")]
        address: String,

        /// The main file of the project.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// A tag, a branch, or the whole ID of a commit, instead of the branch that the repository shows
        /// first.
        #[arg(long, value_name = "NAME")]
        revision: Option<String>,

        /// A folder in the repository, from its top. Paths start there, and nothing else counts.
        #[arg(long, value_name = "PATH")]
        folder: Option<String>,

        /// What `use` calls it, instead of the last part of the address or the folder.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },

    /// Take another commit of a repository, and write its ID into the source.
    #[command(after_help = "\
Examples:
  keela import update ada                   Take what it has now
  keela import update ada --revision v1.3   Take a tag, a branch, or a commit")]
    Update {
        /// Its name in the source.
        #[arg(value_name = "NAME")]
        name: String,

        /// The main file of the project.
        #[arg(default_value = "main.keela")]
        file: PathBuf,

        /// A tag, a branch, or the whole ID of a commit, instead of the branch that the repository shows
        /// first.
        #[arg(long, value_name = "NAME")]
        revision: Option<String>,
    },

    /// Get what a project imports and is not here yet.
    ///
    /// The files have to match the checksum in `keela.lock`. For a commit that is not in there yet, it adds
    /// the checksum.
    Fetch {
        /// The main file of the project.
        #[arg(default_value = "main.keela")]
        file: PathBuf,
    },
}

#[derive(Subcommand)]
enum TargetCommand {
    /// Install a plugin, or another version of it.
    ///
    /// Keela comes with plugins for some agents, which `keela target list` names.
    ///
    /// A plugin runs with your rights, and Keela does not lock it in, so install only one that you
    /// trust. Keela keeps a copy, and refuses it once that is not the same any more.
    #[command(after_help = "\
Examples:
  keela target add codex                        Show the checksum of the one that comes with Keela, and ask
  keela target add ./keela-paper                Take the plugin from a file
  keela target add ./keela-paper --sha256 HEX   Take only the file with this checksum
  keela target add codex --allow                Agree without a question, as in a script")]
    Add {
        /// The name of a target whose plugin comes with Keela, or the path of one file that can run by itself.
        #[arg(value_name = "PLUGIN")]
        program: PathBuf,

        /// The checksum that its author gives for it.
        #[arg(long, value_name = "HEX", value_parser = target::checksum)]
        sha256: Option<String>,

        /// Trust the program, and let it replace another one, without being asked.
        #[arg(long)]
        allow: bool,
    },

    /// Show the plugins that are installed, and which others come with Keela.
    List,

    /// Remove a plugin. What it wrote for a setup stays.
    Remove {
        /// The name of its target, as in `targets`.
        #[arg(value_name = "NAME")]
        name: String,
    },

    /// Try a plugin, and say which requirements it meets.
    ///
    /// It runs the plugin with your rights, in an empty folder that it takes for its home. So try only
    /// one that you trust.
    #[command(after_help = "\
Examples:
  keela target test ./my-plugin          Try a program
  keela target test node my-plugin.js    Try a script with what runs it
  keela target test --fixtures setups ./my-plugin
                                         Also try whole setups, each with its files")]
    Test {
        /// A folder with whole setups to try, each in a folder with a `project` or a `home` in it.
        #[arg(long, value_name = "FOLDER")]
        fixtures: Option<PathBuf>,

        /// Store the answers for each setup that has none yet, to compare later ones with.
        #[arg(long, requires = "fixtures")]
        record: bool,

        /// The program of the plugin.
        #[arg(value_name = "PROGRAM")]
        program: PathBuf,

        /// What the program gets each time.
        #[arg(value_name = "ARGUMENT", trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
}

/// What becomes of the programs that a setup installs, and of those that take a file of it.
#[derive(clap::Args)]
struct Programs {
    /// Give a program this setup, although it is set up already and not by this one, or install another version
    /// than the one of somebody else. The name is the one of its target. Can be there several times.
    #[arg(long, value_name = "NAME")]
    replace: Vec<String>,

    /// Only write files. Keela then installs nothing, and neither asks nor changes the programs that take them.
    #[arg(long, conflicts_with = "replace")]
    files_only: bool,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(asked) => return help::show(&asked),
    };

    let report = match cli.command {
        Command::Build { file, output, system, target, home } => {
            build::run(&file, build::Wanted { output, system, target, is_home: home })
        }

        Command::Check { file, target } => check::run(&file, target.as_deref()),
        Command::Explain { name } => explain::run(name.as_deref()),

        Command::Export { target, home, output, reviewed } => {
            export::run(&target, home, output, reviewed)
        }

        Command::Fmt { paths, check } => fmt::run(&paths, check),

        Command::Plan { file, target, home, overwrite, programs, check, commands, output } => {
            let overwrite = overwrite.into_iter().collect();
            let wish = plan::Wish {
                target,
                is_home: home,
                overwrite,
                replace: programs.replace.into_iter().collect(),
                versions: BTreeMap::new(),
                is_files_only: programs.files_only,
                output,
                is_change: false,
                is_check: check,
                has_commands: commands,
            };

            plan::run(&file, &wish)
        }

        Command::Apply { file, target, home, overwrite, programs, plan, yes, allow, install } => {
            let overwrite = overwrite.into_iter().collect();
            let wish = plan::Wish {
                target,
                is_home: home,
                overwrite,
                replace: programs.replace.into_iter().collect(),
                versions: BTreeMap::new(),
                is_files_only: programs.files_only,
                output: None,
                is_change: true,
                is_check: false,
                has_commands: false,
            };

            apply::run(&file, wish, plan.as_deref(), &apply::Answers { yes, allow, install })
        }

        Command::Remove { file, target, home, overwrite, yes } => {
            let overwrite = overwrite.into_iter().collect();
            let wish = plan::Wish {
                target,
                is_home: home,
                overwrite,
                replace: BTreeSet::new(),
                versions: BTreeMap::new(),
                is_files_only: true,
                output: None,
                is_change: true,
                is_check: false,
                has_commands: false,
            };

            apply::remove(&file, &wish, &apply::Answers { yes, allow: false, install: false })
        }

        Command::Run { file, memory, allow } => run::run(&file, memory as usize * 1_000_000, allow),

        Command::Import { command } => match command {
            ImportCommand::Add { address, file, folder, revision, name } => {
                let wanted = import::Wanted {
                    address: &address,
                    folder: folder.as_deref(),
                    revision: revision.as_deref(),
                    name,
                };

                import::add(wanted, &file)
            }

            ImportCommand::Update { name, file, revision } => {
                import::update(&name, &file, revision.as_deref())
            }

            ImportCommand::Fetch { file } => import::fetch(&file),
        },

        Command::Folder { command } => match command {
            FolderCommand::Add { folder, path } => folder::add(&folder, &path),
            FolderCommand::List => folder::list(),
            FolderCommand::Remove { folder } => folder::remove(&folder),
        },

        Command::Secret { command } => match command {
            SecretCommand::Add { name, place } => secret::add(&name, &place),
            SecretCommand::List => secret::list(),
            SecretCommand::Remove { name } => secret::remove(&name),
        },

        Command::Target { command } => match command {
            TargetCommand::Add { program, sha256, allow } => {
                target::add(&program, sha256.as_deref(), allow)
            }

            TargetCommand::List => target::list(),
            TargetCommand::Remove { name } => target::remove(&name),

            TargetCommand::Test { fixtures, record, program, arguments } => {
                target::test(program, arguments, fixtures.as_deref(), record)
            }
        },

        Command::Version => Report::version(),
    };

    match show(&report, cli.json) {
        // A reader that closed the pipe has all it wanted, as with `keela version | head -0`.
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            // Nothing more can be done when this fails too.
            let _ = writeln!(io::stderr(), "keela: {error}");

            ExitCode::FAILURE
        }

        _ => report.exit_code(),
    }
}

fn show(report: &Report, is_json: bool) -> io::Result<()> {
    if is_json {
        return writeln!(io::stdout(), "{}", report.json());
    }

    // What a program printed is not mixed with what is said about it. The failures come even when nobody
    // takes the rest.
    let shown = if report.has_run {
        write!(anstream::stderr(), "{}", report.result())
    } else {
        write!(anstream::stdout(), "{}", report.result())
    };

    let failures = report.failures();

    // They are one text for somebody who sees both.
    let is_one = io::stdout().is_terminal() && io::stderr().is_terminal();
    let has_both = !failures.is_empty() && !report.result().is_empty();
    let space = if is_one && has_both { "\n" } else { "" };

    write!(anstream::stderr(), "{space}{failures}")?;

    shown.and_then(|()| io::stdout().flush())
}
