//! Where Pi comes from.
//!
//! These are the programs of its releases, which need nothing else on a computer. The list with the checksums is one of the
//! files there: <https://github.com/earendil-works/pi/releases>.

use keela_target::{
    Archive, Build, Install, Latest, Packed, Processor, Program, Reading, Sum, System,
};

const PROGRAM: &str = "pi";
const RELEASES: &str = "https://github.com/earendil-works/pi/releases";

/// The first host only leads to the files, and they are on the second one.
const HOSTS: [&str; 2] = ["github.com", "release-assets.githubusercontent.com"];

/// There is none for a Linux with musl, such as Alpine.
const BUILDS: [(System, Processor, &str); 6] = [
    (System::Linux, Processor::X86_64, "linux-x64.tar.gz"),
    (System::Linux, Processor::Aarch64, "linux-arm64.tar.gz"),
    (System::Macos, Processor::X86_64, "darwin-x64.tar.gz"),
    (System::Macos, Processor::Aarch64, "darwin-arm64.tar.gz"),
    (System::Windows, Processor::X86_64, "windows-x64.zip"),
    (System::Windows, Processor::Aarch64, "windows-arm64.zip"),
];

pub fn install() -> Install {
    let builds = BUILDS.iter().map(|(system, processor, end)| {
        // Only the archives for Windows have everything at the top.
        let (kind, folder) = match system {
            System::Windows => (Archive::Zip, None),
            _ => (Archive::TarGz, Some(PROGRAM.to_owned())),
        };

        Build {
            system: *system,
            processor: *processor,
            at: format!("{RELEASES}/download/v{{version}}/pi-{end}"),
            sha256: Sum::Listed,
            packed: Some(Packed { r#as: kind, folder }),
        }
    });

    Install {
        program: PROGRAM.to_owned(),
        version: vec!["--version".to_owned()],
        // Older ones do not know everything that a setup writes.
        oldest: Some("1.3.0".to_owned()),
        updates: Vec::new(),
        needs: None,
        hosts: HOSTS.map(str::to_owned).into(),
        latest: Latest {
            at: format!("{RELEASES}/latest"),
            read: Reading::Redirect,
            after: "v".to_owned(),
        },
        checksums: format!("{RELEASES}/download/v{{version}}/SHA256SUMS"),
        builds: builds.collect(),
        commands: vec![Program { name: PROGRAM.to_owned(), file: PROGRAM.to_owned() }],
    }
}
