//! What the target plugins of this repository say and do, compared with what is stored.
//!
//! `make record` stores it again. Read the difference before you commit it.

use std::fs;
use std::path::{Path, PathBuf};

mod features;
#[cfg(unix)]
mod setups;

/// A target plugin of this repository.
struct Program {
    /// The folder of its package.
    folder: PathBuf,
    path: PathBuf,
}

/// Finds every plugin, so that no list has to name a new one. Each is a program with fixtures of its own.
///
/// They are other packages, which are only there when somebody built them, too.
fn plugins() -> Option<Vec<Program>> {
    let built = Path::new(env!("CARGO_BIN_EXE_keela")).parent().unwrap();
    let mut found = Vec::new();

    for entry in fs::read_dir(repository().join("keela-plugins")).unwrap() {
        let folder = entry.unwrap().path();

        if !folder.join("fixtures").is_dir() || !folder.join("src/main.rs").is_file() {
            continue;
        }

        let name = format!("keela-plugin-{}", folder.file_name().unwrap().to_str().unwrap());
        let path = built.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));

        // Where somebody promised to build them, a test must not leave itself out.

        assert!(
            path.exists() || std::env::var_os("KEELA_NEEDS_PLUGIN").is_none(),
            "{} is not there. Build it with `cargo build -p {name}`",
            path.display()
        );

        if !path.exists() {
            return None;
        }

        found.push(Program { folder, path });
    }

    found.sort_by(|one, other| one.folder.cmp(&other.folder));

    assert!(!found.is_empty());

    Some(found)
}

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

/// Compares a text with the one that is stored, or stores it.
fn compare(path: &Path, text: &str) {
    if std::env::var_os("KEELA_RECORD").is_some() {
        fs::write(path, text).unwrap();
        return;
    }

    // Git can end the lines in another way on Windows.
    let stored = fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");

    let differs = text
        .lines()
        .zip(stored.lines().chain(std::iter::repeat("nothing more")))
        .enumerate()
        .find(|(_, (now, before))| now != before);

    let place = match differs {
        Some((index, (now, before))) => {
            format!("Line {} was\n  {before}\nand is\n  {now}", index + 1)
        }

        None => "It ends too early".to_owned(),
    };

    assert!(
        text == stored,
        "{} is out of date. {place}\nRun `make record`, and read the difference before you commit it.",
        path.display()
    );
}
