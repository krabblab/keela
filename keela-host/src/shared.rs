//! Finds and changes what belongs to Keela in a file that other things share, and nothing else in it.

use keela_target::{Format, SECTION_MARK, Value, record_in};

use crate::rendered::write_json;
use crate::targets::checksum;
use crate::{env, json, toml, yaml};

/// Why a file cannot be changed. Whoever shows it says which file it is.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SharedError {
    #[error("line {line}, column {column}: {what}. Correct it, and try again")]
    Broken { line: usize, column: usize, what: String },
    #[error("{} has a value where names have to be, so nothing can be added there. Change it, and try again", shown(.0))]
    NoTable(String),
    #[error("{} is no list, so nothing can be added to it. Change it, and try again", shown(.0))]
    NoList(String),
    #[error("{} is a list of tables, so only a table can be added to it", shown(.0))]
    OnlyTables(String),
    #[error(
        "there are two records with the id `{0}` in one list. Remove one of them, and try again"
    )]
    Twice(String),
    #[error(
        "the marks of Keela for `{0}` are not complete, or there twice. Put them back, or remove them"
    )]
    Marks(String),
    #[error("the value of {} has a line end or a `${{` in it, or ends with a `\\`, which a file like this cannot have. Choose another value", shown(.0))]
    Unfit(String),
    #[error("{} is no name for a variable, or its value has parts of its own, so a file with variables cannot have it", shown(.0))]
    NoVariable(String),
    #[error("{} cannot be changed without changing something else in the file. Write what is around it in another way, end the last line, and try again", shown(.0))]
    Entangled(String),
}

impl SharedError {
    pub(crate) fn broken(text: &str, place: usize, what: &str) -> Self {
        let before = &text[..place];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap_or_default().chars().count() + 1;

        Self::Broken { line, column, what: what.to_owned() }
    }
}

fn shown(key: &str) -> String {
    if key.is_empty() { "the file".to_owned() } else { format!("`{key}`") }
}

/// A file with a change in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub text: String,
    /// The keys of the tables and lists around it that are new, too, from the outside in.
    pub made: Vec<Vec<String>>,
}

/// A value, without how it is written.
#[derive(Clone)]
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

    pub(crate) fn at(&self, key: &[String]) -> Result<Option<&Self>, SharedError> {
        let mut here = self;

        for (depth, name) in key.iter().enumerate() {
            let found = match (here, record_in(name)) {
                (Self::Map(entries), None) => {
                    entries.iter().find(|(other, _)| other == name).map(|(_, value)| value)
                }

                (Self::List(items), Some(id)) => {
                    let mut records = items.iter().filter(|item| item.is_record(id));
                    let record = records.next();

                    // Nobody could say which of them is meant.
                    if records.next().is_some() {
                        return Err(SharedError::Twice(id.to_owned()));
                    }

                    record
                }

                (_, Some(_)) => return Err(SharedError::NoList(key[..depth].join("."))),
                _ => return Err(SharedError::NoTable(key[..depth].join("."))),
            };

            match found {
                Some(value) => here = value,
                None => return Ok(None),
            }
        }

        Ok(Some(here))
    }

    fn is_record(&self, id: &str) -> bool {
        let is_id = |(name, value): &(String, Self)| {
            name == "id" && matches!(value, Self::Text(text) if text == id)
        };

        matches!(self, Self::Map(entries) if entries.iter().any(is_id))
    }

    /// Everything else than what is at a key. What is empty on the way there does not count, because it
    /// comes and goes with it.
    fn without(mut self, key: &[String]) -> Self {
        fn clear(here: &mut Tree, key: &[String]) {
            let Some((name, rest)) = key.split_first() else { return };

            let is_left = |value: &mut Tree| {
                clear(value, rest);

                !rest.is_empty() && !value.is_empty()
            };

            match (here, record_in(name)) {
                (Tree::Map(entries), None) => {
                    entries.retain_mut(|(other, value)| other != name || is_left(value));
                }

                (Tree::List(items), Some(id)) => {
                    items.retain_mut(|item| {
                        // Its id comes and goes with it.
                        !item.is_record(id)
                            || is_left(item)
                                && !matches!(item, Tree::Map(entries) if entries.len() == 1)
                    });
                }

                _ => {}
            }
        }

        clear(&mut self, key);
        self
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Map(entries) => entries.is_empty(),
            Self::List(items) => items.is_empty(),
            Self::Text(_) | Self::Plain(_) => false,
        }
    }

    pub(crate) fn is_same(&self, other: &Self) -> bool {
        self.print("") == other.print("")
    }

    /// A single value, also a number.
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Plain(text) => Some(text),
            Self::List(_) | Self::Map(_) => None,
        }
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

pub(crate) fn tree(text: &str, format: Format) -> Result<Tree, SharedError> {
    match format {
        Format::Json => json::tree(text),
        Format::Toml => toml::tree(text),
        Format::Yaml => yaml::tree(text),
        Format::Env => env::tree(text),
    }
}

pub(crate) fn whole(format: Format, value: &Value, fill: &impl Fn(&str) -> String) -> Tree {
    match format {
        Format::Toml => toml::whole(value, fill),
        Format::Yaml => yaml::whole(value, fill),
        Format::Env => env::whole(value, fill),

        // Keela wrote it itself, so it can be read.
        Format::Json => json::tree(&json_of(value, fill)).unwrap_or(Tree::List(Vec::new())),
    }
}

/// The checksum that a value will have in a file.
pub fn print(format: Format, value: &Value, fill: &impl Fn(&str) -> String, salt: &str) -> String {
    whole(format, value, fill).print(salt)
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
    Ok(tree(text, format)?.at(key)?.map(|found| found.print(salt)))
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
    list(&tree(text, format)?, key, salt)
}

fn list(tree: &Tree, key: &[String], salt: &str) -> Result<Vec<String>, SharedError> {
    match tree.at(key)? {
        None => Ok(Vec::new()),
        Some(Tree::List(items)) => Ok(items.iter().map(|item| item.print(salt)).collect()),
        Some(_) => Err(SharedError::NoList(key.join("."))),
    }
}

/// Puts a value at a key, in the place of what is there. A value that is there already changes nothing.
///
/// # Errors
///
/// Fails like [`entry`], and when something else in the file would change with it.
pub fn put_entry(
    text: &str,
    format: Format,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    let before = tree(text, format)?;

    let wanted = whole(format, value, fill);

    if before.at(key)?.is_some_and(|found| found.is_same(&wanted)) {
        return Ok(Edited { text: text.to_owned(), made: Vec::new() });
    }

    let ways = match format {
        Format::Json => vec![json::put(text, key, &json_of(value, fill))?],
        Format::Toml => toml::put(text, key, value, fill)?,
        Format::Yaml => vec![yaml::put(text, key, value, fill)?],
        Format::Env => vec![env::put(text, key, value, fill)?],
    };

    let made = missing(&before, key, key.len());

    let text = first(ways, format, &before, key, |after| {
        after.at(key).is_ok_and(|found| found.is_some_and(|found| found.is_same(&wanted)))
    })?;

    Ok(Edited { text, made })
}

/// Adds an item behind the others in the list at a key.
///
/// # Errors
///
/// Fails like [`items`] and [`put_entry`].
pub fn add_item(
    text: &str,
    format: Format,
    key: &[String],
    value: &Value,
    fill: &impl Fn(&str) -> String,
) -> Result<Edited, SharedError> {
    let before = tree(text, format)?;
    let mut wanted = list(&before, key, "")?;

    wanted.push(whole(format, value, fill).print(""));

    let ways = match format {
        Format::Json => vec![json::add(text, key, &json_of(value, fill))?],
        Format::Toml => toml::add(text, key, value, fill)?,
        Format::Yaml => vec![yaml::add(text, key, value, fill)?],
        Format::Env => return Err(SharedError::NoList(key.join("."))),
    };

    // The list is around it, too.
    let made = missing(&before, key, key.len() + 1);

    let text = first(ways, format, &before, key, |after| {
        list(after, key, "").is_ok_and(|found| found == wanted)
    })?;

    Ok(Edited { text, made })
}

/// Takes away the entry at a key. What was around it stays.
///
/// # Errors
///
/// Fails like [`put_entry`].
pub fn remove_entry(text: &str, format: Format, key: &[String]) -> Result<String, SharedError> {
    let before = tree(text, format)?;

    if before.at(key)?.is_none() {
        return Ok(text.to_owned());
    }

    let way = match format {
        Format::Json => json::remove(text, key)?,
        Format::Toml => toml::remove(text, key)?,
        Format::Yaml => yaml::remove(text, key)?,
        Format::Env => env::remove(text, key)?,
    };

    first(vec![way], format, &before, key, |after| !matches!(after.at(key), Ok(Some(_))))
}

/// Takes one item out of the list at a key. The list stays, also when it is empty then.
///
/// # Errors
///
/// Fails like [`items`] and [`put_entry`].
pub fn remove_item(
    text: &str,
    format: Format,
    key: &[String],
    index: usize,
) -> Result<String, SharedError> {
    let before = tree(text, format)?;
    let mut wanted = list(&before, key, "")?;

    if index >= wanted.len() {
        return Ok(text.to_owned());
    }

    wanted.remove(index);

    let way = match format {
        Format::Json => json::take(text, key, index)?,
        Format::Toml => toml::take(text, key, index)?,
        Format::Yaml => yaml::take(text, key, index)?,
        Format::Env => return Ok(text.to_owned()),
    };

    first(vec![way], format, &before, key, |after| {
        list(after, key, "").is_ok_and(|found| found == wanted)
    })
}

/// Takes away the table or list at a key when nothing is in it, also no comment. A record goes with whatever its
/// program wrote into it. Without a key, it says whether the whole file is empty like that, and gives an empty text.
///
/// # Errors
///
/// Fails like [`remove_entry`].
pub fn remove_empty(
    text: &str,
    format: Format,
    key: &[String],
) -> Result<Option<String>, SharedError> {
    let is_record = key.last().is_some_and(|name| record_in(name).is_some());

    let is_bare = match format {
        Format::Json if is_record => Ok(entry(text, format, key, "")?.is_some()),
        Format::Json => json::is_bare(text, key),
        Format::Toml => toml::is_bare(text, key),
        Format::Yaml => yaml::is_bare(text, key),
        Format::Env => Ok(key.is_empty() && env::is_bare(text)),
    };

    match is_bare? {
        false => Ok(None),
        true if key.is_empty() => Ok(Some(String::new())),
        true => remove_entry(text, format, key).map(Some),
    }
}

/// Whether a record has nothing in it but its `id`.
///
/// # Errors
///
/// Fails like [`entry`].
pub fn is_alone(text: &str, format: Format, key: &[String]) -> Result<bool, SharedError> {
    let tree = tree(text, format)?;

    Ok(match tree.at(key)? {
        Some(Tree::Map(entries)) => entries.len() <= 1,
        _ => true,
    })
}

/// The keys around a place that are not there yet.
fn missing(tree: &Tree, key: &[String], most: usize) -> Vec<Vec<String>> {
    let is_missing = |depth: &usize| !matches!(tree.at(&key[..*depth]), Ok(Some(_)));

    (1..most).filter(is_missing).map(|depth| key[..depth].to_vec()).collect()
}

/// The first text that is right: it says what it should at the key, and the same as before elsewhere.
/// Whatever is wrong in here, nobody loses something in a file by it.
fn first(
    ways: Vec<String>,
    format: Format,
    before: &Tree,
    key: &[String],
    is_right: impl Fn(&Tree) -> bool,
) -> Result<String, SharedError> {
    let rest = before.clone().without(key);

    let is_good = |text: &String| {
        tree(text, format).is_ok_and(|after| is_right(&after) && after.without(key).is_same(&rest))
    };

    ways.into_iter().find(is_good).ok_or_else(|| SharedError::Entangled(key.join(".")))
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
        let mut end = 0;
        let mut found = Vec::new();

        for line in text.split_inclusive('\n') {
            end += line.len();

            // The mark of the whole file is not of the section.
            let line = line.strip_prefix('\u{feff}').unwrap_or(line);

            if line.trim_end() == mark {
                found.push(end - line.len()..end);
            }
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

/// The checksum of a whole file.
pub fn print_text(text: &str, salt: &str) -> String {
    // Git can change how lines end.
    checksum(format!("{salt}{}", text.replace("\r\n", "\n")).as_bytes())
}

/// The checksum of a section, which ends with one line end in a file.
pub fn print_section(text: &str, salt: &str) -> String {
    print_text(&format!("{}\n", text.trim_end()), salt)
}
