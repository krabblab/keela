//! The systems that a program can be built for, and how a runtime says which one it is for.

use std::env::consts::{ARCH, OS};
use std::str;

/// A system with its processor.
#[derive(Debug, PartialEq, Eq)]
pub struct System {
    /// What people call it, as in `linux-x86_64`.
    pub name: &'static str,

    /// What compilers call it.
    pub triple: &'static str,
}

/// Every system that Keela supports.
pub const SYSTEMS: [System; 6] = [
    System { name: "linux-x86_64", triple: "x86_64-unknown-linux-gnu" },
    System { name: "linux-aarch64", triple: "aarch64-unknown-linux-gnu" },
    System { name: "macos-x86_64", triple: "x86_64-apple-darwin" },
    System { name: "macos-aarch64", triple: "aarch64-apple-darwin" },
    System { name: "windows-x86_64", triple: "x86_64-pc-windows-msvc" },
    System { name: "windows-aarch64", triple: "aarch64-pc-windows-msvc" },
];

impl System {
    /// This system, if Keela supports it.
    pub fn here() -> Option<&'static Self> {
        SYSTEMS.iter().find(|system| system.name == format!("{OS}-{ARCH}"))
    }

    /// How the name of an executable ends.
    pub fn suffix(&self) -> &'static str {
        if self.name.starts_with("windows") { ".exe" } else { "" }
    }
}

const START: &str = "keela-runtime ";

/// What a runtime carries in its file, so that `keela build` never packs a program onto one that
/// could not load it.
///
/// It is text with a fixed length, because it has to be found in an executable of another system.
pub const RUNTIME_MARK: [u8; 64] =
    joined(&[START, env!("CARGO_PKG_VERSION"), " ", OS, "-", ARCH, "\n"]);

const fn joined<const SIZE: usize>(parts: &[&str]) -> [u8; SIZE] {
    let mut whole = [0; SIZE];
    let mut end = 0;
    let mut part = 0;

    while part < parts.len() {
        let bytes = parts[part].as_bytes();
        let mut index = 0;

        while index < bytes.len() {
            whole[end] = bytes[index];
            end += 1;
            index += 1;
        }

        part += 1;
    }

    whole
}

/// The version of a runtime and the name of its system, if this is a runtime.
pub fn runtime_of(executable: &[u8]) -> Option<(&str, &str)> {
    let start = START.as_bytes();

    executable
        .windows(RUNTIME_MARK.len())
        .filter(|part| part.starts_with(start))
        .find_map(|part| read(&part[start.len()..]))
}

// The code that looks for the mark can be in the same file, so its start alone is not enough.
fn read(mark: &[u8]) -> Option<(&str, &str)> {
    let end = mark.iter().position(|byte| *byte == b'\n')?;
    let (version, system) = str::from_utf8(&mark[..end]).ok()?.split_once(' ')?;

    SYSTEMS.iter().any(|known| known.name == system).then_some((version, system))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runtime_says_what_it_is_for() {
        let file = [&b"code keela-runtime but not here"[..], &[0; 90], &RUNTIME_MARK, b"more"];
        let here = System::here().unwrap();

        assert_eq!(runtime_of(&file.concat()), Some((env!("CARGO_PKG_VERSION"), here.name)));
    }

    #[test]
    fn another_file_is_no_runtime() {
        for file in [&b""[..], b"keela-runtime 0.1.0", b"keela-runtime 0.1.0 amiga-68000\n"] {
            let file = [file, &[0; 64]].concat();

            assert_eq!(runtime_of(&file), None);
        }
    }
}
