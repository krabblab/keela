//! Where Claude Code comes from.
//!
//! See <https://code.claude.com/docs/en/setup>. The page on checking a download names the host, the manifest, and the
//! place of each file, and the script for installing it uses the same ones.

use keela_target::{Build, Install, Latest, Processor, Program, Reading, Sum, System};

const HOST: &str = "downloads.claude.ai";
const RELEASES: &str = "https://downloads.claude.ai/claude-code-releases";

const PROGRAM: &str = "claude";

/// Every kind of computer that has a file, with the name of its folder.
const BUILDS: [(System, Processor, &str); 8] = [
    (System::Linux, Processor::X86_64, "linux-x64"),
    (System::Linux, Processor::Aarch64, "linux-arm64"),
    (System::LinuxMusl, Processor::X86_64, "linux-x64-musl"),
    (System::LinuxMusl, Processor::Aarch64, "linux-arm64-musl"),
    (System::Macos, Processor::X86_64, "darwin-x64"),
    (System::Macos, Processor::Aarch64, "darwin-arm64"),
    (System::Windows, Processor::X86_64, "win32-x64"),
    (System::Windows, Processor::Aarch64, "win32-arm64"),
];

pub fn install() -> Install {
    let builds = BUILDS.iter().map(|(system, processor, name)| {
        let file = if *system == System::Windows { "claude.exe" } else { PROGRAM };

        Build {
            system: *system,
            processor: *processor,
            at: format!("{RELEASES}/{{version}}/{name}/{file}"),
            sha256: Sum::Json(["platforms", name, "checksum"].map(str::to_owned).to_vec()),
            packed: None,
        }
    });

    Install {
        program: PROGRAM.to_owned(),
        version: vec!["--version".to_owned()],
        // Before it, nothing stops all of its own updates: <https://code.claude.com/docs/en/changelog>.
        oldest: Some("2.1.118".to_owned()),
        // It would only refuse, because of `DISABLE_UPDATES`.
        updates: Vec::new(),
        needs: None,
        hosts: vec![HOST.to_owned()],
        latest: Latest {
            at: format!("{RELEASES}/latest"),
            read: Reading::Text,
            after: String::new(),
        },
        checksums: format!("{RELEASES}/{{version}}/manifest.json"),
        builds: builds.collect(),
        commands: vec![Program { name: PROGRAM.to_owned(), file: PROGRAM.to_owned() }],
    }
}
