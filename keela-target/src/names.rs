//! Names and paths that mean the same on every system.

/// The longest name of a block. It becomes the name of a file with every target.
pub const LONGEST_NAME: usize = 64;

/// Names that Windows keeps for devices, whatever comes after a dot.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Whether a block can have this name.
pub fn is_name(name: &str) -> bool {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');

    name.len() <= LONGEST_NAME
        && name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name.bytes().all(is_plain)
        && !is_device(name)
}

/// The name of a block that has a word of the language in front of its brace. Agents share the rules for the name of a skill,
/// which can have a `-`, and neither a `_` nor a capital letter. A word is the other way round:
/// <https://agentskills.io/specification>.
pub fn name_for(kind: &str, word: &str) -> String {
    if kind != "skill" {
        return word.to_owned();
    }

    let parts: Vec<_> = word.split('_').filter(|part| !part.is_empty()).collect();

    parts.join("-").to_ascii_lowercase()
}

/// Whether Windows takes the name of a file for a device.
fn is_device(file: &str) -> bool {
    let stem = file.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let port = stem.strip_prefix("com").or_else(|| stem.strip_prefix("lpt"));

    DEVICES.contains(&stem.as_str())
        || port.is_some_and(|port| port.len() == 1 && port.as_bytes()[0].is_ascii_digit())
}

/// Whether a path stays in the folder it begins in, and means the same file on every system. Letters
/// outside of ASCII have several ways to be written, and some cannot be seen.
pub fn is_inside(path: &str) -> bool {
    // Without `~`, because Windows gives long names a second one with it.
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_. /".contains(letter);

    let is_part = |part: &str| {
        !part.is_empty()
            && !part.starts_with(' ')
            && !part.ends_with(['.', ' '])
            && !is_device(part)
    };

    path.chars().all(is_plain) && path.split('/').all(is_part)
}

/// Whether a path leads into a folder. The folder itself does not.
pub fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The id in a part of a key such as `[id=paper-notes]`. It leads to one record in a list of a JSON file.
pub fn record_in(part: &str) -> Option<&str> {
    part.strip_prefix("[id=")?.strip_suffix(']').filter(|id| is_name(id))
}

/// Whether a setup can name a secret like this, and its environment variable.
pub fn is_secret_name(name: &str) -> bool {
    const LONGEST: usize = 100;

    name.len() <= LONGEST
        && is_variable(name)
        && !name.contains(|letter: char| letter.is_ascii_lowercase())
}

pub fn is_variable(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Paths that are together in one folder. On some systems `A` and `a` are one file.
pub struct Together<'p> {
    /// In small letters, and in order.
    paths: Vec<(String, &'p str)>,
}

impl<'p> Together<'p> {
    pub fn new(paths: impl Iterator<Item = &'p str>) -> Self {
        let mut paths: Vec<_> = paths.map(|path| (path.to_ascii_lowercase(), path)).collect();

        paths.sort();
        // Very many entries can be in one file.
        paths.dedup();

        Self { paths }
    }

    /// Another path that cannot be there at the same time.
    pub fn clash(&self, path: &str) -> Option<&'p str> {
        let small = path.to_ascii_lowercase();
        let as_folder = format!("{small}/");
        let at = |wanted: &str| self.paths.partition_point(|(other, _)| other.as_str() < wanted);

        let below = self.paths.get(at(&as_folder));
        let below = below.filter(|(other, _)| other.starts_with(&as_folder));

        let same = self.paths[at(&small)..].iter().take_while(|(other, _)| *other == small);
        let same = same.map(|(_, other)| *other).find(|other| *other != path);

        below.map(|(_, other)| *other).or(same)
    }
}

/// Whether a character would show as nothing, or as something else than itself.
pub fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180e}' | '\u{3164}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}
