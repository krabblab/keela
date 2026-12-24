//! How paths are written, above all on Windows. What Windows does with a path is a rule about its text, which any system
//! can test.
//!
//! See <https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file>.

use std::path::{Path, PathBuf};

/// The start of a path that Windows takes as it stands.
const VERBATIM: &str = r"\\?\";

/// How long a path is that every program can use, without the zero at its end. A folder has to leave room for the name
/// of a file in the old form.
const MOST_PLAIN: usize = 247;

/// Names of devices, whatever ends they have. Those with a number follow.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];

fn is_letter(drive: &str) -> bool {
    drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic()
}

/// Windows writes a path whose links are resolved as `\\?\C:\...`. People do not, and many programs cannot read it. So it
/// gets its usual form, unless that would be too long or mean something else.
pub(crate) fn plain_form(path: &Path) -> PathBuf {
    match path.to_str().and_then(windows_plain_form) {
        Some(plain) if cfg!(windows) => PathBuf::from(plain),
        _ => path.to_owned(),
    }
}

fn windows_plain_form(text: &str) -> Option<String> {
    let rest = text.strip_prefix(VERBATIM)?;

    let (plain, inside) = if let Some(share) = rest.strip_prefix(r"UNC\") {
        (format!(r"\\{share}"), share)
    } else {
        let (drive, inside) = rest.split_once(":\\")?;

        if !is_letter(drive) {
            return None;
        }

        (rest.to_owned(), inside)
    };

    let is_usual =
        inside.is_empty() || inside.trim_end_matches('\\').split('\\').all(is_usual_name);

    (is_usual && plain.encode_utf16().count() <= MOST_PLAIN).then_some(plain)
}

/// Whether a name in a path stays what it is without the start that Windows takes as it stands.
fn is_usual_name(name: &str) -> bool {
    // A device also counts with an end, as in `nul.txt`, and with spaces before that.
    let device =
        name.split(['.', ':']).next().unwrap_or_default().trim_end_matches(' ').to_lowercase();

    let is_numbered = NUMBERED_DEVICES.iter().any(|start| {
        let number = device.strip_prefix(start).unwrap_or_default();

        matches!(
            number,
            "0" | "1"
                | "2"
                | "3"
                | "4"
                | "5"
                | "6"
                | "7"
                | "8"
                | "9"
                | "\u{b9}"
                | "\u{b2}"
                | "\u{b3}"
        )
    });

    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(|letter: char| letter.is_control() || r#"/<>:"|?*"#.contains(letter))
        && !DEVICES.contains(&device.as_str())
        && !is_numbered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gets_the_form_that_it_can_read() {
        for (text, wanted) in [
            (r"\\?\D:\a\tmp\role.md", r"D:\a\tmp\role.md"),
            (r"\\?\C:\", r"C:\"),
            (r"\\?\C:\notes\console\common.md", r"C:\notes\console\common.md"),
            (r"\\?\UNC\there\notes\a", r"\\there\notes\a"),
        ] {
            assert_eq!(windows_plain_form(text).as_deref(), Some(wanted), "{text}");
        }

        let long = format!(r"\\?\C:\{}\role.md", "a".repeat(240));

        for text in [
            &long,
            r"\\?\C:\a\nul",
            r"\\?\C:\a\NUL.txt",
            r"\\?\C:\Aux \b",
            r"\\?\C:\com1.log",
            "\\\\?\\C:\\lpt\u{b2}",
            r"\\?\C:\a.\b",
            r"\\?\C:\a \b",
            r"\\?\C:\a/b",
            r"\\?\C:\a\..\b",
            r"\\?\C:\a\\b",
            r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\a",
            r"C:\a",
            "/a",
        ] {
            assert_eq!(windows_plain_form(text), None, "{text}");
        }
    }
}
