//! Where Gemini CLI comes from.
//!
//! Each release has one archive for all computers, with scripts for Node.js. GitHub itself says its checksum:
//! <https://github.com/google-gemini/gemini-cli/releases>.

use keela_target::{
    Archive, Build, Install, Latest, Needs, Packed, Processor, Program, Reading, Sum, System,
};

const PROGRAM: &str = "gemini";
const RELEASES: &str = "https://github.com/google-gemini/gemini-cli/releases";
const ABOUT: &str = "https://api.github.com/repos/google-gemini/gemini-cli/releases/tags";

/// The second host only leads to the files, and they are on the third one.
const HOSTS: [&str; 3] = ["api.github.com", "github.com", "release-assets.githubusercontent.com"];

/// Nothing in it is made for one system. The Linux with musl stands for both.
const SYSTEMS: [System; 3] = [System::LinuxMusl, System::Macos, System::Windows];

pub fn install() -> Install {
    let builds = SYSTEMS.into_iter().flat_map(|system| {
        [Processor::X86_64, Processor::Aarch64].map(|processor| Build {
            system,
            processor,
            at: format!("{RELEASES}/download/v{{version}}/gemini-cli-bundle.zip"),
            sha256: Sum::Release,
            packed: Some(Packed { r#as: Archive::Zip, folder: None }),
        })
    });

    Install {
        program: PROGRAM.to_owned(),
        version: vec!["--version".to_owned()],
        // The rules and settings that a setup writes were only looked up from there on.
        oldest: Some("0.74.0".to_owned()),
        updates: Vec::new(),
        // See <https://geminicli.com/docs/get-started/installation>.
        needs: Some(Needs { node: "20.0.0".to_owned() }),
        hosts: HOSTS.map(str::to_owned).into(),
        latest: Latest {
            at: format!("{RELEASES}/latest"),
            read: Reading::Redirect,
            after: "v".to_owned(),
        },
        checksums: format!("{ABOUT}/v{{version}}"),
        builds: builds.collect(),
        commands: vec![Program { name: PROGRAM.to_owned(), file: "gemini.js".to_owned() }],
    }
}
