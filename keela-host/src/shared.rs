//! Finds and changes what belongs to Keela in a file that other things share, and nothing else in it.

use keela_target::{Format, SECTION_MARK, Value};

use crate::rendered::write_json;
use crate::targets::checksum;
use crate::{json, toml};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SharedError {
    #[error("line {line}, column {column}: {what}")]
    Broken { line: usize, column: usize, what: String },
    #[error("{} has a value where names have to be", shown(.0))]
    NoTable(String),
    #[error("{} is no list", shown(.0))]
    NoList(String),
    #[error(
        "the marks of Keela for `{0}` are not complete, or there twice. Put them back, or remove them"
    )]
    Marks(String),
}

fn shown(key: &str) -> String {
    if key.is_empty() { "the file".to_owned() } else { format!("`{key}`") }
}

/// A file with a change in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub text: String,
    /// How much around the change is new, too, so that it can go away together with it.
    pub made: usize,
}

/// A value, without how it is written.
pub(crate) enum Tree {
    Map(Vec<(String, Self)>),
    List(Vec<Self>),
    Text(String),
    /// What has only one form: numbers, dates, and `true`.
    Plain(String),
}

impl Tree {
    /// A checksum that is the same however a file is laid out. The salt keeps others from comparing it
    /// with a list of values that they know.
    fn print(&self, salt: &str) -> String {
        let mut text = salt.to_owned();

        self.write(&mut text);
        checksum(text.as_bytes())
    }

    fn write(&self, text: &mut String) {
        // The length keeps two values from looking like one.
        let sized = |text: &mut String, kind: char, part: &str| {
            text.push_str(&format!("{kind}{}:{part}", part.len()));
        };

        match self {
            Self::Text(part) => sized(text, 't', part),
            Self::Plain(part) => sized(text, 'p', part),

            Self::List(items) => {
                text.push_str(&format!("l{}:", items.len()));
                items.iter().for_each(|item| item.write(text));
            }

            Self::Map(entries) => {
                let mut entries: Vec<_> = entries.iter().collect();

                entries.sort_by(|(one, _), (other, _)| one.cmp(other));
                text.push_str(&format!("m{}:", entries.len()));

                for (key, value) in entries {
                    sized(text, 'k', key);
                    value.write(text);
                }
            }
        }
    }
}

/// The checksum that a value will have in a file.
pub fn print(format: Format, value: &Value, fill: &impl Fn(&str) -> String, salt: &str) -> String {
    match format {
        Format::Json => json::whole(&json_of(value, fill)).print(salt),
        Format::Toml => toml::whole(value, fill).print(salt),
    }
}

/// The checksum of the entry at a key, when there is one.
///
/// # Errors
///
/// Fails when the file cannot be read as its format, or has something else on the way.
pub fn entry(
    text: &str,
    format: Format,
    key: &[String],
    salt: &str,
) -> Result<Option<String>, SharedError> {
    Ok(find(text, format, key)?.map(|found| found.print(salt)))
}

/// The checksums of the items in the list at a key.
///
/// # Errors
///
/// Fails like [`entry`], and when there is something else than a list.
pub fn items(
    text: &str,
    format: Format,
    key: &[String],
    salt: &str,
) -> Result<Vec<String>, SharedError> {
    match find(text, format, key)? {
        None => Ok(Vec::new()),
        Some(Tree::List(items)) => Ok(items.iter().map(|item| item.print(salt)).collect()),
        Some(_) => Err(SharedError::NoList(key.join("."))),
    }
}

fn find(text: &str, format: Format, key: &[String]) -> Result<Option<Tree>, SharedError> {
    match format {
        Format::Json => json::find(text, key),
        Format::Toml => toml::find(text, key),
    }
}

/// Puts a value at a key, in the place of what is there.
///
/// # Errors
///
/// Fails like [`entry`].
pub fn put_entry(
    text: &str,
    format: Format,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    match format {
        Format::Json => json::put(text, key, &json_of(value, fill)),
        Format::Toml => toml::put(text, key, value, fill),
    }
}

/// Adds an item behind the others in the list at a key.
///
/// # Errors
///
/// Fails like [`items`].
pub fn add_item(
    text: &str,
    format: Format,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    match format {
        Format::Json => json::add(text, key, &json_of(value, fill)),
        Format::Toml => toml::add(text, key, value, fill),
    }
}

/// Takes away the entry at a key, and up to `made` of what is around it once that is empty.
///
/// # Errors
///
/// Fails like [`entry`].
pub fn remove_entry(
    text: &str,
    format: Format,
    key: &[String],
    made: usize,
) -> Result<String, SharedError> {
    match format {
        Format::Json => json::remove(text, key, made),
        Format::Toml => toml::remove(text, key, made),
    }
}

/// Takes one item out of the list at a key, and up to `made` of what is around it once that is empty.
///
/// # Errors
///
/// Fails like [`items`].
pub fn remove_item(
    text: &str,
    format: Format,
    key: &[String],
    index: usize,
    made: usize,
) -> Result<String, SharedError> {
    match format {
        Format::Json => json::take(text, key, index, made),
        Format::Toml => toml::take(text, key, index, made),
    }
}

fn json_of(value: &Value, fill: &impl Fn(&str) -> String) -> String {
    let mut text = String::new();

    write_json(value, 0, fill, &mut text);
    text
}

/// The text between the marks of Keela for a name.
///
/// # Errors
///
/// Fails when only one of the marks is there, or one is there twice.
pub fn section<'t>(text: &'t str, name: &str) -> Result<Option<&'t str>, SharedError> {
    Ok(marked(text, name)?.map(|found| &text[found.inside]))
}

/// Puts a text between the marks for a name, or at the end of the file when there are none.
///
/// # Errors
///
/// Fails like [`section`].
pub fn put_section(text: &str, name: &str, section: &str) -> Result<String, SharedError> {
    let line = if text.contains("\r\n") { "\r\n" } else { "\n" };

    let section = section.trim_end().replace("\r\n", "\n").replace('\n', line);
    let section = format!("{section}{line}");

    if let Some(found) = marked(text, name)? {
        return Ok(format!(
            "{}{section}{}",
            &text[..found.inside.start],
            &text[found.inside.end..]
        ));
    }

    let gap = match text {
        "" => String::new(),
        text if text.ends_with('\n') => line.to_owned(),
        _ => line.repeat(2),
    };

    Ok(format!("{text}{gap}{}{line}{section}{}{line}", begin(name), end(name)))
}

/// Takes away the marks for a name with everything between them.
///
/// # Errors
///
/// Fails like [`section`].
pub fn remove_section(text: &str, name: &str) -> Result<String, SharedError> {
    let Some(found) = marked(text, name)? else {
        return Ok(text.to_owned());
    };

    let before = &text[..found.whole.start];

    // The empty line before it came with it.
    let before = ["\r\n", "\n"]
        .into_iter()
        .find_map(|line| before.strip_suffix(line).filter(|rest| rest.ends_with('\n')))
        .unwrap_or(before);

    Ok(format!("{before}{}", &text[found.whole.end..]))
}

struct Marked {
    whole: std::ops::Range<usize>,
    inside: std::ops::Range<usize>,
}

fn begin(name: &str) -> String {
    format!("{SECTION_MARK} begin {name} -->")
}

fn end(name: &str) -> String {
    format!("{SECTION_MARK} end {name} -->")
}

fn marked(text: &str, name: &str) -> Result<Option<Marked>, SharedError> {
    let lines_with = |mark: String| {
        let mut start = 0;
        let mut found = Vec::new();

        for line in text.split_inclusive('\n') {
            if line.trim_end() == mark {
                found.push(start..start + line.len());
            }

            start += line.len();
        }

        found
    };

    match (lines_with(begin(name)).as_slice(), lines_with(end(name)).as_slice()) {
        ([], []) => Ok(None),

        ([begin], [end]) if begin.end <= end.start => {
            Ok(Some(Marked { whole: begin.start..end.end, inside: begin.end..end.start }))
        }

        _ => Err(SharedError::Marks(name.to_owned())),
    }
}

/// The checksum of a text, such as a whole file or a section.
pub fn print_text(text: &str, salt: &str) -> String {
    // Git can change how lines end.
    checksum(format!("{salt}{}", text.replace("\r\n", "\n")).as_bytes())
}
