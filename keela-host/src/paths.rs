//! How paths are written. One place can have many names, above all on Windows. What Windows does with a path is a rule
//! about its text, which any system can test.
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

/// The parts of a path in a form in which one place has one name. Letters in another case are the same on macOS and
/// Windows, and where they are not, a warning too many does no harm.
pub(crate) type Key = Vec<String>;

/// The key of a path, or nothing when only the system can tell where it is.
pub(crate) fn key(path: &Path) -> Option<Key> {
    let text = path.to_string_lossy();

    if cfg!(windows) {
        return windows_key(&text, &std::env::var("COMPUTERNAME").unwrap_or_default());
    }

    Some(path.components().map(|part| folded(&part.as_os_str().to_string_lossy())).collect())
}

/// Letters that differ only in their case become the same. Some have more than two forms.
pub(crate) fn folded(name: &str) -> String {
    name.chars().flat_map(char::to_uppercase).flat_map(char::to_lowercase).collect()
}

/// The key of a path of Windows, whose first part is the drive or the share. There is none for what only the system can
/// lead to a place, such as a volume by its number, or a share of this same computer.
fn windows_key(text: &str, computer: &str) -> Option<Key> {
    let text = folded(text).replace('/', "\\");

    // All of these can begin the same path.
    let (is_share, rest) = if let Some(rest) = text
        .strip_prefix(r"\\?\")
        .or_else(|| text.strip_prefix(r"\\.\"))
        .or_else(|| text.strip_prefix(r"\??\"))
    {
        match rest.strip_prefix(r"unc\") {
            Some(rest) => (true, rest),
            None => (false, rest),
        }
    } else {
        text.strip_prefix(r"\\").map_or((false, text.as_str()), |rest| (true, rest))
    };

    let mut parts = rest.split('\\').filter(|part| !part.is_empty());

    let first = parts.next()?;

    let start = if is_share {
        let share = parts.next()?;

        if is_this_computer(first, &folded(computer)) {
            // `d$` is the whole drive.
            format!("{}:", share.strip_suffix('$').filter(|drive| is_letter(drive))?)
        } else {
            format!(r"\\{first}\{share}")
        }
    } else {
        first.strip_suffix(':').filter(|drive| is_letter(drive))?;
        first.to_owned()
    };

    let mut key = vec![start];

    for part in parts {
        match part {
            "." => {}

            ".." => {
                if key.len() > 1 {
                    key.pop();
                }
            }

            // Windows drops the end of such a name, and takes what follows a colon for a part of the same file.
            _ => {
                let name = part.split(':').next().unwrap_or_default();

                key.push(name.trim_end_matches(['.', ' ']).to_owned());
            }
        }
    }

    Some(key)
}

fn is_this_computer(name: &str, computer: &str) -> bool {
    let name = name.split('@').next().unwrap_or_default();
    let host = name.split('.').next().unwrap_or_default();

    name == "localhost"
        || name.starts_with("127.")
        || name.ends_with(".ipv6-literal.net")
        || !computer.is_empty() && host == computer
}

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

    fn windows(text: &str) -> Option<String> {
        windows_key(text, "MyPC").map(|key| key.join("|"))
    }

    #[test]
    fn one_place_on_windows_has_one_key() {
        for text in [
            r"D:\a\Keela\tmp",
            r"d:\A\keela\TMP",
            r"\\?\D:\a\keela\tmp",
            r"\\.\D:\a\keela\tmp",
            r"\??\D:\a\keela\tmp",
            "D:/a/keela/tmp/",
            "//?/D:/a/keela/tmp",
            r"D:\a\.\keela\\other\..\tmp",
            r"D:\..\a\keela\tmp",
            r"D:\a\keela. \tmp...",
            r"D:\a\keela\tmp::$INDEX_ALLOCATION",
            r"\\localhost\d$\a\keela\tmp",
            r"\\?\UNC\127.0.0.1\D$\a\keela\tmp",
            r"\\mypc\d$\a\keela\tmp",
            r"\\MYPC.example.com\D$\a\keela\tmp",
        ] {
            assert_eq!(windows(text).as_deref(), Some("d:|a|keela|tmp"), "{text}");
        }

        for text in [r"\\There\Notes\a", "//there/notes/a", r"\\?\UNC\there\notes\A"] {
            assert_eq!(windows(text).as_deref(), Some(r"\\there\notes|a"), "{text}");
        }

        assert_eq!(windows(r"E:\a\keela\tmp").as_deref(), Some("e:|a|keela|tmp"));
        assert_eq!(windows(r"D:\"), Some("d:".to_owned()));
        assert_eq!(folded("\u{3c2}\u{17f}"), folded("\u{3a3}S"));
    }

    /// Such a path can lead anywhere, so nobody may take it for another place.
    #[test]
    fn a_path_that_only_windows_can_follow_has_no_key() {
        for text in [
            r"\\?\Volume{b75e2c83-0000-0000-0000-602f00000000}\a",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\a",
            r"\\.\pipe\a",
            r"\\localhost\shared\a",
            r"\\there",
            r"\a",
            "D:a",
            "a",
            "",
        ] {
            assert_eq!(windows(text), None, "{text}");
        }
    }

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
