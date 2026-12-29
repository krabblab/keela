//! A made-up program that Keela installs, and its plugin in one, for the tests of Keela.

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use keela_target::{
    Archive, Block, Build, Description, Existing, Export, Feature, Install, Latest, Location,
    Output, Packed, Processor, Program, Proposal, Reading, Refused, Scope, Sum, System, Target,
    serve,
};

/// The program says the version that is beside its folder, so the tests need only one to have many.
fn main() -> ExitCode {
    if std::env::args().len() < 2 {
        return match serve(&Loom, io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }

    let version = std::env::current_exe()
        .and_then(|program| program.canonicalize())
        .map(|program| program.ancestors().nth(2).map(|folder| folder.join("version")))
        .and_then(|path: Option<PathBuf>| std::fs::read_to_string(path.unwrap_or_default()));

    match version {
        Ok(version) => {
            println!("loom {} (made up)", version.trim());
            ExitCode::SUCCESS
        }

        Err(_) => {
            eprintln!("a thread is missing");
            ExitCode::FAILURE
        }
    }
}

struct Loom;

const FILE: &str = ".loom/pattern.txt";

impl Target for Loom {
    fn describe(&self) -> Description {
        let place = |scope| Location { scope, path: FILE.to_owned() };

        Description {
            name: "loom".to_owned(),
            title: "Loom".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            features: vec![Feature {
                of: "setup".to_owned(),
                field: "instructions".to_owned(),
                words: None,
                scope: None,
            }],
            options: Vec::new(),
            places: vec![place(Scope::Project), place(Scope::Home)],
            reads: vec![place(Scope::Project), place(Scope::Home)],
            hiding: Vec::new(),
            locks: Vec::new(),
            programs: Vec::new(),
            takes: None,
            install: Some(install()),
            by_hand: None,
            moved_by: Vec::new(),
        }
    }

    fn export(&self, _: Scope, _: &[Existing]) -> Result<Export, String> {
        Ok(Export::default())
    }

    fn write(&self, _: Scope, blocks: &[Block]) -> Result<Proposal, Refused> {
        let texts = blocks.iter().filter_map(|block| block.field("instructions")?.value.as_text());

        let text = texts.collect::<Vec<_>>().join("\n");

        let output =
            || Output::File { path: FILE.to_owned(), text: text.clone(), is_executable: false };

        Ok(Proposal {
            outputs: (!text.is_empty()).then(output).into_iter().collect(),
            commands: Vec::new(),
        })
    }
}

fn install() -> Install {
    let systems = [
        (System::Linux, "linux"),
        (System::LinuxMusl, "musl"),
        (System::Macos, "macos"),
        (System::Windows, "windows"),
    ];

    let processors = [(Processor::X86_64, "x86_64"), (Processor::Aarch64, "aarch64")];

    let builds = systems.into_iter().flat_map(|(system, of)| {
        processors.into_iter().map(move |(processor, with)| Build {
            system,
            processor,
            at: format!("https://loom.example/{{version}}/loom-{of}-{with}.tar.gz"),
            sha256: Sum::Listed,
            packed: Some(Packed {
                r#as: Archive::TarGz,
                folder: Some("loom-{version}".to_owned()),
            }),
        })
    });

    let command = |name: &str| Program { name: name.to_owned(), file: format!("bin/{name}") };

    Install {
        program: "loom".to_owned(),
        version: vec!["--version".to_owned()],
        oldest: Some("1.2.0".to_owned()),
        updates: Vec::new(),
        needs: None,
        hosts: vec!["loom.example".to_owned()],
        latest: Latest {
            at: "https://loom.example/latest".to_owned(),
            read: Reading::Text,
            after: String::new(),
        },
        checksums: "https://loom.example/{version}/SHA256SUMS".to_owned(),
        builds: builds.collect(),
        commands: vec![command("loom"), command("loomd")],
    }
}
