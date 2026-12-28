//! Where Codex comes from.
//!
//! OpenAI documents its script for this: <https://learn.chatgpt.com/docs/codex/cli>. The addresses and the names are those
//! that the script itself uses: <https://github.com/openai/codex/blob/main/scripts/install/install.sh>.

use keela_target::{
    Archive, Build, Install, Latest, Packed, Processor, Program, Reading, Sum, System,
};

const HOST: &str = "releases.openai.com";
const RELEASE: &str = "https://releases.openai.com/codex/releases/{version}";

/// Every kind of computer that has a package. Those for Linux need no library of the system.
const BUILDS: [(System, Processor, &str); 6] = [
    (System::LinuxMusl, Processor::X86_64, "x86_64-unknown-linux-musl"),
    (System::LinuxMusl, Processor::Aarch64, "aarch64-unknown-linux-musl"),
    (System::Macos, Processor::X86_64, "x86_64-apple-darwin"),
    (System::Macos, Processor::Aarch64, "aarch64-apple-darwin"),
    (System::Windows, Processor::X86_64, "x86_64-pc-windows-msvc"),
    (System::Windows, Processor::Aarch64, "aarch64-pc-windows-msvc"),
];

/// The second one is a helper. On a Mac, Codex looks for it beside the command that somebody called.
const COMMANDS: [&str; 2] = ["codex", "codex-code-mode-host"];

pub fn install() -> Install {
    let builds = BUILDS.iter().map(|(system, processor, name)| Build {
        system: *system,
        processor: *processor,
        at: format!("{RELEASE}/codex-package-{name}.tar.gz"),
        sha256: Sum::Listed,
        packed: Some(Packed { r#as: Archive::TarGz, folder: None }),
    });

    let commands = COMMANDS
        .iter()
        .map(|name| Program { name: (*name).to_owned(), file: format!("bin/{name}") });

    Install {
        program: COMMANDS[0].to_owned(),
        version: vec!["--version".to_owned()],
        oldest: None,
        updates: Vec::new(),
        needs: None,
        hosts: vec![HOST.to_owned()],
        latest: Latest {
            at: format!("https://{HOST}/codex/channels/latest"),
            read: Reading::Json(vec!["tag_name".to_owned()]),
            after: "rust-v".to_owned(),
        },
        checksums: format!("{RELEASE}/codex-package_SHA256SUMS"),
        builds: builds.collect(),
        commands: commands.collect(),
    }
}
