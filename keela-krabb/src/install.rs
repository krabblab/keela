//! Where Krabb comes from.
//!
//! See <https://github.com/krabblab/krabb/blob/main/krabb-docs/workflows.md#manual-download>.

use keela_target::{
    Archive, Build, Install, Latest, ONLY, Packed, Processor, Program, Reading, Sum, System,
};

use crate::commands::PROGRAM;

const RELEASES: &str = "https://github.com/krabblab/krabb/releases";

/// The first host only leads to the files, and they are on the second one.
const HOSTS: [&str; 2] = ["github.com", "release-assets.githubusercontent.com"];

const BUILDS: [(System, Processor, &str); 6] = [
    (System::Linux, Processor::X86_64, "x86_64-unknown-linux-gnu.tar.gz"),
    (System::Linux, Processor::Aarch64, "aarch64-unknown-linux-gnu.tar.gz"),
    (System::Macos, Processor::X86_64, "x86_64-apple-darwin.tar.gz"),
    (System::Macos, Processor::Aarch64, "aarch64-apple-darwin.tar.gz"),
    (System::Windows, Processor::X86_64, "x86_64-pc-windows-msvc.zip"),
    (System::Windows, Processor::Aarch64, "aarch64-pc-windows-msvc.zip"),
];

pub fn install() -> Install {
    let builds = BUILDS.iter().map(|(system, processor, end)| {
        let kind = if *system == System::Windows { Archive::Zip } else { Archive::TarGz };

        Build {
            system: *system,
            processor: *processor,
            // 0.1 only has this name, and 0.2 has the same file with it and with `krabb-v`.
            at: format!("{RELEASES}/download/v{{version}}/krabb-core-v{{version}}-{end}"),
            sha256: Sum::Listed,
            // The folder in it is named like the archive in 0.1, and not in 0.2.
            packed: Some(Packed { r#as: kind, folder: Some(ONLY.to_owned()) }),
        }
    });

    let commands = [PROGRAM, "krabb-daemon"]
        .map(|name| Program { name: name.to_owned(), file: format!("bin/{name}") });

    Install {
        program: PROGRAM.to_owned(),
        version: vec!["--version".to_owned()],
        oldest: Some("0.1.4".to_owned()),
        updates: vec!["update".to_owned(), "{version}".to_owned()],
        needs: None,
        hosts: HOSTS.map(str::to_owned).to_vec(),
        latest: Latest {
            at: format!("{RELEASES}/latest"),
            read: Reading::Redirect,
            after: "v".to_owned(),
        },
        checksums: format!("{RELEASES}/download/v{{version}}/SHA256SUMS"),
        builds: builds.collect(),
        commands: commands.to_vec(),
    }
}
