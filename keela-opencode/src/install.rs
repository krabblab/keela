//! Where OpenCode comes from.
//!
//! These are the files of its releases, which its documentation offers for a download by hand:
//! <https://opencode.ai/docs>. The list with the checksums is one of them.

use keela_target::{
    Archive, Build, Install, Latest, Packed, Processor, Program, Reading, Sum, System,
};

const PROGRAM: &str = "opencode";
const RELEASES: &str = "https://github.com/anomalyco/opencode/releases";

/// The first host only leads to the files, and they are on the second one.
const HOSTS: [&str; 2] = ["github.com", "release-assets.githubusercontent.com"];

/// Those for x86-64 are the ones for every such processor. The others there need AVX2, and Keela does not look for it.
const BUILDS: [(System, Processor, &str); 8] = [
    (System::Linux, Processor::X86_64, "linux-x64-baseline.tar.gz"),
    (System::Linux, Processor::Aarch64, "linux-arm64.tar.gz"),
    (System::LinuxMusl, Processor::X86_64, "linux-x64-baseline-musl.tar.gz"),
    (System::LinuxMusl, Processor::Aarch64, "linux-arm64-musl.tar.gz"),
    (System::Macos, Processor::X86_64, "darwin-x64-baseline.zip"),
    (System::Macos, Processor::Aarch64, "darwin-arm64.zip"),
    (System::Windows, Processor::X86_64, "windows-x64-baseline.zip"),
    (System::Windows, Processor::Aarch64, "windows-arm64.zip"),
];

pub fn install() -> Install {
    let builds = BUILDS.iter().map(|(system, processor, end)| {
        let kind = if end.ends_with(".zip") { Archive::Zip } else { Archive::TarGz };

        Build {
            system: *system,
            processor: *processor,
            at: format!("{RELEASES}/download/v{{version}}/opencode-{end}"),
            sha256: Sum::Listed,
            packed: Some(Packed { r#as: kind, folder: None }),
        }
    });

    Install {
        program: PROGRAM.to_owned(),
        version: vec!["--version".to_owned()],
        // Older ones do not know everything that a setup writes, and OpenCode 1 reads other files.
        oldest: Some("2.4.0".to_owned()),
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
