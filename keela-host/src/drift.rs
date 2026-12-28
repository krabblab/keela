//! What somebody changed after Keela wrote it, for people to look at before they choose.
//!
//! Anybody can have written it, so a difference is short, has nothing that moves a cursor, and shows a
//! value only where the setup has one that is no secret.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Display, Formatter, Write};

use keela_target::{
    Format, Value, asked_value, has_private_key, is_hidden, is_suspect, names_secret,
};

use crate::ownership::Part;
use crate::plan::Action;
use crate::shared::{Tree, whole};

/// More than somebody reads in a plan. The file has all of it.
const MOST_LINES: usize = 40;

const MOST_LETTERS: usize = 200;

/// More than most code is indented.
const MOST_BLANKS: usize = 8;

/// Longer than what follows the name of a secret, so none is shown because its end is far away.
const MOST_READ: usize = 10_000;

/// Finding what two texts have in common takes as many steps as their lines multiplied.
const MOST_STEPS: usize = 1_000_000;

pub(crate) const COVERED: &str = "[not shown]";

/// A part that is not as Keela wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub target: String,
    pub part: Part,
    /// What Keela does with it, once somebody chose that.
    pub action: Action,
    /// Whether somebody chose it. Without that, it stays as it is.
    pub is_overwritten: bool,
    pub diff: Diff,
}

/// What goes away and what comes when a part is overwritten.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub lines: Vec<DiffLine>,
    /// How many lines are left out.
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// Whether the setup has it, and not the file.
    pub is_new: bool,
    /// Without its sign. It can be printed as it is.
    pub text: String,
}

impl Diff {
    /// Compares a text with the one that the setup has, if it still has one. `secrets` are the values that
    /// must not be shown.
    pub(crate) fn of_text(found: &str, wanted: Option<&str>, secrets: &[&str]) -> Self {
        let found = found.replace("\r\n", "\n");
        let wanted = wanted.map(|wanted| wanted.replace("\r\n", "\n"));

        // An empty line at the end shows whether the last one has an end.
        let found = Side::new(&found, secrets);
        let wanted = wanted.as_deref().map(|wanted| Side::new(wanted, secrets)).unwrap_or_default();

        let mut diff = Self::default();

        for (is_new, line) in changed(&found.lines, &wanted.lines) {
            let side = if is_new { &wanted } else { &found };

            diff.push(is_new, || side.shown(line));
        }

        diff
    }

    /// Only how long a text is that the setup has no more. A secret of a part that is gone can be in it, and nobody
    /// knows its value any longer.
    pub(crate) fn unseen(found: &str) -> Self {
        Self { lines: Vec::new(), more: found.lines().count() }
    }

    /// Compares an entry with the value that the setup has for it, if it still has one.
    pub(crate) fn of_entry(
        key: &[String],
        found: &Tree,
        wanted: Option<Wanted<'_>>,
        value_of: &impl Fn(&str) -> String,
        secrets: &[&str],
    ) -> Self {
        let mut comparison = Comparison { secrets, diff: Self::default() };
        let name = Name::of(key);

        match wanted {
            None => comparison.all(false, &name, found, false),

            Some(Wanted { format, value, places, is_known }) => {
                let real = &whole(format, value, value_of);
                let shown = &whole(format, value, &named);

                let is_there = |place: &Vec<String>| match (found.at(place), real.at(place)) {
                    (Ok(Some(found)), Ok(Some(real))) => found.is_same(real),
                    _ => false,
                };

                // A secret that is not where it was can be anywhere, also under another name.
                let is_open = is_known && places.iter().all(is_there);

                comparison.compare(&name, found, Pair { real, shown }, is_open);
            }
        }

        comparison.diff
    }

    /// An item of the setup that is not there. Nothing says which one it became.
    pub(crate) fn of_item(key: &[String], format: Format, value: &Value, secrets: &[&str]) -> Self {
        let mut comparison = Comparison { secrets, diff: Self::default() };

        comparison.all(true, &Name::of(key), &whole(format, value, &named), true);
        comparison.diff
    }

    fn push(&mut self, is_new: bool, text: impl FnOnce() -> String) {
        if self.lines.len() < MOST_LINES {
            self.lines.push(DiffLine { is_new, text: visible(&text()) });
        } else {
            self.more += 1;
        }
    }
}

/// What the setup has for an entry.
pub(crate) struct Wanted<'v> {
    pub format: Format,
    pub value: &'v Value,
    /// The places in it that have a secret.
    pub places: &'v BTreeSet<Vec<String>>,
    /// Whether each of these secrets has a value, and Keela never wrote one to another place.
    pub is_known: bool,
}

/// More names than somebody reads in one line.
const MOST_NAMES: usize = 5;

/// What an entry that Keela did not write has beyond the one of the setup, by its names. They show no value.
#[derive(Debug, Default)]
pub(crate) struct Beyond {
    /// What the setup has nothing for.
    unknown: Names,
    /// What the setup has something else for.
    different: Names,
    /// Whether the setup has a secret in the place of another text.
    has_secret: bool,
}

#[derive(Debug, Default)]
struct Names {
    shown: Vec<String>,
    more: usize,
}

impl Names {
    fn push(&mut self, name: &Name<'_>, secrets: &[&str]) {
        if self.shown.len() == MOST_NAMES {
            self.more += 1;
            return;
        }

        self.shown.push(format!("`{}`", visible(&name.shown(secrets))));
    }

    fn after(&self, what: &str) -> Option<String> {
        let names = self.shown.join(", ");

        let more = match self.more {
            0 => String::new(),
            more => format!(", and {more} more"),
        };

        (!self.shown.is_empty()).then(|| format!("{what} {names}{more}"))
    }
}

impl Beyond {
    pub(crate) fn new(
        key: &[String],
        found: &Tree,
        (format, value): (Format, &Value),
        value_of: &impl Fn(&str) -> String,
        secrets: &[&str],
    ) -> Self {
        let mut beyond = Self::default();

        let real = &whole(format, value, value_of);
        let shown = &whole(format, value, &named);

        beyond.look(&Name::of(key), found, Pair { real, shown }, secrets);
        beyond
    }

    fn look(&mut self, name: &Name<'_>, found: &Tree, wanted: Pair<'_>, secrets: &[&str]) {
        if found.is_same(wanted.real) {
            return;
        }

        match (found, wanted.real, wanted.shown) {
            (Tree::Map(found), Tree::Map(real), Tree::Map(shown)) => {
                let keys = real
                    .iter()
                    .zip(shown)
                    .map(|((key, real), (_, shown))| (key.as_str(), Pair { real, shown }));

                let wanted: HashMap<_, _> = keys.collect();

                for (key, value) in found {
                    let name = name.key(key);

                    match wanted.get(key.as_str()) {
                        Some(wanted) => self.look(&name, value, *wanted, secrets),
                        None => self.unknown.push(&name, secrets),
                    }
                }
            }

            (Tree::List(found), Tree::List(real), Tree::List(shown))
                if found.len() == real.len() =>
            {
                for (index, (found, (real, shown))) in
                    found.iter().zip(real.iter().zip(shown)).enumerate()
                {
                    self.look(&name.index(index), found, Pair { real, shown }, secrets);
                }
            }

            // Only a secret makes the two differ.
            (found, real, shown)
                if found.as_text().is_some()
                    && shown.as_text().is_some()
                    && !shown.is_same(real) =>
            {
                self.has_secret = true;
            }

            _ => self.different.push(name, secrets),
        }
    }

    /// Why an entry is in the way, and what somebody can do about it. `names` are the secrets of the setup in it.
    pub(crate) fn why(&self, names: &BTreeSet<String>) -> String {
        let unknown = self.unknown.after("nothing for");
        let different = self.different.after("something else for");
        let parts: Vec<_> = unknown.into_iter().chain(different).collect();

        if !parts.is_empty() {
            return format!(
                "it is there already, and Keela did not write it. The setup has {}. Move it away, or bring that \
                 into the setup if it has a place for it",
                parts.join(", and ")
            );
        }

        let except = if self.has_secret {
            let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();

            format!(", with the value of {} from the environment", names.join(" and "))
        } else {
            String::new()
        };

        format!(
            "it is there already, and the setup has all of it{except}. Remove it from the file, and Keela writes it"
        )
    }
}

/// The name of a value, which is only put together for a line that somebody sees.
struct Name<'n> {
    around: Option<&'n Name<'n>>,
    last: Last<'n>,
}

enum Last<'n> {
    Key(&'n str),
    Index(usize),
}

impl<'n> Name<'n> {
    fn of(key: &'n [String]) -> Self {
        Self { around: None, last: Last::Key(key.last().map_or("", String::as_str)) }
    }

    fn key(&'n self, key: &'n str) -> Self {
        Self { around: Some(self), last: Last::Key(key) }
    }

    fn index(&'n self, index: usize) -> Self {
        Self { around: Some(self), last: Last::Index(index) }
    }

    /// The name as everybody can see it. Somebody can have put a secret where a name has to be, and each
    /// part is looked at alone, because the dots between them hide where one begins.
    fn shown(&self, secrets: &[&str]) -> String {
        let name = self.to_string();

        if self.has_secret(secrets) || is_covered(&name, secrets) {
            COVERED.to_owned()
        } else {
            name
        }
    }

    fn has_secret(&self, secrets: &[&str]) -> bool {
        let is_secret = matches!(self.last, Last::Key(key) if is_covered(key, secrets));

        is_secret || self.around.is_some_and(|around| around.has_secret(secrets))
    }
}

impl Display for Name<'_> {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        if let Some(around) = self.around {
            around.fmt(to)?;
        }

        match self.last {
            Last::Key(key) if self.around.is_some() => write!(to, ".{key}"),
            Last::Key(key) => to.write_str(key),
            Last::Index(index) => write!(to, "[{index}]"),
        }
    }
}

/// Two values that are compared part by part.
struct Comparison<'s> {
    secrets: &'s [&'s str],
    diff: Diff,
}

impl Comparison<'_> {
    /// Goes through both as long as they are built the same. A value of the file can be shown when the setup
    /// has one in the same place, and `is_open` says that no secret can be there.
    fn compare(&mut self, name: &Name<'_>, found: &Tree, wanted: Pair<'_>, is_open: bool) {
        if found.is_same(wanted.real) {
            return;
        }

        match (found, wanted.real, wanted.shown) {
            (Tree::Map(found), Tree::Map(real), Tree::Map(shown)) => {
                let keys = real
                    .iter()
                    .zip(shown)
                    .map(|((key, real), (_, shown))| (key.as_str(), Pair { real, shown }));

                let wanted: HashMap<_, _> = keys.collect();

                for (key, value) in found {
                    let name = name.key(key);

                    let Some(wanted) = wanted.get(key.as_str()) else {
                        self.all(false, &name, value, false);
                        continue;
                    };

                    self.compare(&name, value, *wanted, is_open);
                }

                let there: HashSet<_> = found.iter().map(|(key, _)| key).collect();

                for (key, value) in shown.iter().filter(|(key, _)| !there.contains(key)) {
                    self.all(true, &name.key(key), value, true);
                }
            }

            (Tree::List(found), Tree::List(real), Tree::List(shown))
                if found.len() == real.len() =>
            {
                let words: Vec<_> = found.iter().filter_map(Tree::as_text).collect();
                let is_open = is_open && !is_suspect(&words.join(" "));
                let wanted = real.iter().zip(shown);
                let mut before = None;

                for (index, (found, (real, shown))) in found.iter().zip(wanted).enumerate() {
                    let is_open = is_open && !before.is_some_and(names_secret);

                    self.compare(&name.index(index), found, Pair { real, shown }, is_open);

                    before = found.as_text();
                }
            }

            _ => {
                let is_single = found.as_text().is_some() && wanted.shown.as_text().is_some();

                self.all(false, name, found, is_single && is_open);
                self.all(true, name, wanted.shown, true);
            }
        }
    }

    /// Everything in a value, one line for each.
    fn all(&mut self, is_new: bool, name: &Name<'_>, tree: &Tree, is_shown: bool) {
        match tree {
            Tree::Map(entries) if !entries.is_empty() => {
                for (key, value) in entries {
                    self.all(is_new, &name.key(key), value, is_shown);
                }
            }

            Tree::List(items) if !items.is_empty() => {
                for (index, item) in items.iter().enumerate() {
                    self.all(is_new, &name.index(index), item, is_shown);
                }
            }

            _ => {
                let secrets = self.secrets;

                self.diff.push(is_new, || line_of(is_new, name, tree, is_shown, secrets));
            }
        }
    }
}

/// One value with its name, or without what nobody should see.
fn line_of(is_new: bool, name: &Name<'_>, tree: &Tree, is_shown: bool, secrets: &[&str]) -> String {
    let value = match tree {
        Tree::Map(_) => "{}".to_owned(),
        Tree::List(_) => "[]".to_owned(),
        Tree::Text(text) => format!("\"{text}\""),
        Tree::Plain(text) => text.clone(),
    };

    let name = name.shown(secrets);
    let line = format!("{name} = {value}");

    // The setup has a text that everybody can read, and the file can have a real one in its place.
    let is_asked = !is_new && asked_value(&beginning(&line)).is_some();

    if is_shown && !is_asked && !is_covered(&line, secrets) {
        line
    } else {
        format!("{name} = {COVERED}")
    }
}

/// What the setup has, with the values of its secrets and with their names.
#[derive(Clone, Copy)]
struct Pair<'t> {
    real: &'t Tree,
    shown: &'t Tree,
}

/// What is shown in the place of a secret.
fn named(name: &str) -> String {
    format!("${{{name}}}")
}

fn is_covered(text: &str, secrets: &[&str]) -> bool {
    is_suspect(&beginning(text)) || secrets.iter().any(|secret| text.contains(secret))
}

/// As much of a text as can say something about the letters that are shown. A long row of blanks is short
/// there, so it is here, too.
fn beginning(text: &str) -> String {
    let mut blanks = 0;

    let is_shown = |letter: &char| {
        blanks = if is_blank(*letter) { blanks + 1 } else { 0 };

        blanks <= MOST_BLANKS
    };

    text.chars().filter(is_shown).take(MOST_READ).collect()
}

/// The lines of a text, and which of them nobody should see.
#[derive(Default)]
struct Side<'t> {
    lines: Vec<&'t str>,
    /// The lines of a private key, of a secret with several lines, or with the value of a telling name.
    covered: Vec<bool>,
    secrets: &'t [&'t str],
}

impl<'t> Side<'t> {
    fn new(text: &'t str, secrets: &'t [&'t str]) -> Self {
        let lines: Vec<_> = text.split('\n').collect();
        let mut is_key = false;
        let mut is_asked = false;
        let mut block = None;
        let mut covered = Vec::with_capacity(lines.len());

        for line in &lines {
            let was_key = is_key;

            if has_private_key(line) {
                is_key = line.contains("BEGIN") && !line.contains("-----END");
            }

            let is_blank = line.trim().is_empty();
            let indent = line.len() - line.trim_start().len();

            // Everything that is further in belongs to the name above it, as in YAML.
            block = block.filter(|outer| is_blank || indent > *outer);

            let value = asked_value(line);

            // `|` and `>` say in YAML that the value is on the next lines, as nothing at all does.
            let is_sign = |value: &str| {
                value.is_empty()
                    || value.starts_with(['|', '>']) && !value.contains(char::is_alphabetic)
            };

            let has_value = value.is_some_and(|value| !is_sign(value));

            covered.push(was_key || is_key || is_asked || block.is_some() || has_value);

            // Behind a comment, an anchor, or a type, it is there, too.
            is_asked =
                value.is_some_and(|value| is_sign(value) || value.starts_with(['#', '&', '!']));

            if is_asked {
                block = block.or(Some(indent));
            }
        }

        for secret in secrets.iter().filter(|secret| secret.contains('\n')) {
            for (start, _) in text.match_indices(secret) {
                let first = text[..start].matches('\n').count();
                let last = first + secret.matches('\n').count();

                covered[first..=last].fill(true);
            }
        }

        Self { lines, covered, secrets }
    }

    fn shown(&self, index: usize) -> String {
        let line = self.lines[index];

        if self.covered[index] || is_covered(line, self.secrets) {
            COVERED.to_owned()
        } else {
            line.to_owned()
        }
    }
}

/// The lines that only one side has, in their order: whether it is the second side, and which line.
fn changed(old: &[&str], new: &[&str]) -> Vec<(bool, usize)> {
    let start = old.iter().zip(new).take_while(|(one, other)| one == other).count();
    let (left, right) = (&old[start..], &new[start..]);
    let same = left.iter().rev().zip(right.iter().rev()).take_while(|(one, other)| one == other);
    let end = same.count();
    let (left, right) = (&left[..left.len() - end], &right[..right.len() - end]);

    let old_lines = |from: usize| (from..left.len()).map(|line| (false, start + line));
    let new_lines = |from: usize| (from..right.len()).map(|line| (true, start + line));

    if left.len().saturating_mul(right.len()) > MOST_STEPS {
        return old_lines(0).chain(new_lines(0)).collect();
    }

    // How many lines the rests of both have in common, from each pair of places on.
    let width = right.len() + 1;
    let mut common = vec![0_u32; (left.len() + 1) * width];

    for (one, line) in left.iter().enumerate().rev() {
        for (other, next) in right.iter().enumerate().rev() {
            let here = one * width + other;

            common[here] = if line == next {
                common[here + width + 1] + 1
            } else {
                common[here + width].max(common[here + 1])
            };
        }
    }

    let (mut one, mut other) = (0, 0);
    let mut found = Vec::new();

    while one < left.len() && other < right.len() {
        let here = one * width + other;

        if left[one] == right[other] {
            one += 1;
            other += 1;
        } else if common[here + width] >= common[here + 1] {
            found.push((false, start + one));
            one += 1;
        } else {
            found.push((true, start + other));
            other += 1;
        }
    }

    found.extend(old_lines(one).chain(new_lines(other)));
    found
}

/// A short line in which every letter shows as itself.
fn visible(text: &str) -> String {
    // Enough blanks make a line look like two, and the second one like a question of Keela.
    let text = count_blanks(text, MOST_BLANKS);
    let mut shown = String::new();

    for letter in text.chars().take(MOST_LETTERS) {
        match letter {
            '\t' | '\r' | '\n' => shown.extend(letter.escape_debug()),
            // Rust takes some of them for letters that can be seen.
            letter if is_hidden(letter) => shown.extend(letter.escape_unicode()),
            letter => shown.push(letter),
        }
    }

    match text.chars().count().saturating_sub(MOST_LETTERS) {
        0 => shown,
        more => format!("{shown} [{more} more letters]"),
    }
}

/// One of them is a letter of Braille without a dot.
fn is_blank(letter: char) -> bool {
    letter.is_whitespace() || letter == '\u{2800}'
}

/// Says how many blanks are in a row when there are more than some.
pub fn count_blanks(text: &str, most: usize) -> String {
    let mut short = String::new();
    let mut rest = text;

    while let Some(start) = rest.find(is_blank) {
        let blanks = &rest[start..];
        let end = blanks.find(|letter| !is_blank(letter)).unwrap_or(blanks.len());
        let number = blanks[..end].chars().count();

        short.push_str(&rest[..start]);

        if number > most {
            let _ = write!(short, " [{number} blanks] ");
        } else {
            short.push_str(&blanks[..end]);
        }

        rest = &blanks[end..];
    }

    short + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(diff: &Diff) -> Vec<String> {
        let sign = |line: &DiffLine| if line.is_new { '+' } else { '-' };

        diff.lines.iter().map(|line| format!("{} {}", sign(line), line.text)).collect()
    }

    #[test]
    fn only_the_lines_that_differ_are_there() {
        let diff = Diff::of_text("a\r\nb\r\nc\r\nd\r\n", Some("a\nx\nc\ny\nd\n"), &[]);

        assert_eq!(lines(&diff), ["- b", "+ x", "+ y"]);
        assert_eq!(lines(&Diff::of_text("a\n", Some("a"), &[])), ["- "]);
        assert_eq!(lines(&Diff::of_text("a\nb", None, &[])), ["- a", "- b"]);
        assert_eq!(Diff::of_text("a\n", Some("a\n"), &[]), Diff::default());
    }

    #[test]
    fn a_long_text_says_what_is_left_out() {
        let long = "x\n".repeat(3_000);
        let diff = Diff::of_text(&long, Some(&"y\n".repeat(3_000)), &[]);

        assert_eq!((diff.lines.len(), diff.more), (MOST_LINES, 6_000 - MOST_LINES));

        let diff = Diff::of_text(&"é".repeat(250), None, &[]);

        assert_eq!(diff.lines[0].text, format!("{} [50 more letters]", "é".repeat(200)));
    }

    #[test]
    fn what_is_left_out_of_a_difference_costs_little() {
        // Each of the entries has the name of the map before its own.
        let time_with = |length: usize, count: usize| {
            let entries = (0..count).map(|key| (key.to_string(), Tree::Plain("1".to_owned())));
            let found = Tree::Map(vec![("x".repeat(length), Tree::Map(entries.collect()))]);
            let value = &Value::Map(Vec::new());
            let places = &BTreeSet::new();
            let start = std::time::Instant::now();

            for wanted in
                [None, Some(Wanted { format: Format::Json, value, places, is_known: true })]
            {
                let diff = Diff::of_entry(&[], &found, wanted, &|_| String::new(), &[]);

                assert_eq!((diff.lines.len(), diff.more), (MOST_LINES, count - MOST_LINES));
            }

            start.elapsed()
        };

        // A fixed limit would measure the machine. A long name costs something once, and many entries do too, but
        // the two together must not cost more than their sum. Copying the name for each entry would.
        let apart = time_with(200_000, 2 * MOST_LINES) + time_with(1, 5_000);
        let together = time_with(200_000, 5_000);

        assert!(together < apart * 4, "{together:?} against {apart:?}");
    }

    #[test]
    fn nothing_in_a_text_can_steer_a_terminal() {
        let diff = Diff::of_text("\u{1b}[2J\tgone\r\u{202e}x\u{9b}2J", None, &[]);

        assert_eq!(lines(&diff), ["- \\u{1b}[2J\\tgone\\r\\u{202e}x\\u{9b}2J"]);
    }

    #[test]
    fn a_letter_that_nobody_sees_and_a_row_of_blanks_show() {
        for (text, shown) in [
            ("a\u{3164}b", "- a\\u{3164}b"),
            ("\u{115f}\u{1160}\u{ffa0}", "- \\u{115f}\\u{1160}\\u{ffa0}"),
            ("\u{34f}\u{200b}", "- \\u{34f}\\u{200b}"),
            ("        if", "-         if"),
            ("a         Overwrite it? [y/N]", "- a [9 blanks] Overwrite it? [y/N]"),
            ("a\u{2800}\u{a0}\u{3000}\t      b", "- a [10 blanks] b"),
        ] {
            assert_eq!(lines(&Diff::of_text(text, None, &[])), [shown], "{text}");
        }

        // The blanks push nothing out of the line, either.
        let text = format!("a{}b", " ".repeat(5_000));

        assert_eq!(lines(&Diff::of_text(&text, None, &[])), ["- a [5000 blanks] b"]);
    }

    #[test]
    fn blanks_do_not_push_a_secret_out_of_sight() {
        let far = " ".repeat(MOST_READ + 1);
        // Made up, and in pieces so that nobody takes it for a real one.
        let key = concat!("gh", "p_abcdefghij0123456789");

        for text in [format!("a{far}{key}"), format!("a password:{far}hunter22x")] {
            assert_eq!(lines(&Diff::of_text(&text, None, &[])), [format!("- {COVERED}")]);

            let found = Tree::Text(text);
            let value = &Value::Text("x".to_owned());
            let places = &BTreeSet::new();
            let wanted = Wanted { format: Format::Json, value, places, is_known: true };
            let diff = Diff::of_entry(&[], &found, Some(wanted), &|_| String::new(), &[]);

            assert_eq!(lines(&diff)[0], format!("-  = {COVERED}"));
        }
    }

    #[test]
    fn a_value_on_the_lines_after_its_name_is_covered() {
        let covered = format!("- {COVERED}");
        let covered = covered.as_str();

        for (text, shown) in [
            (
                "password: |\n  hunter2\n\n  b\nc",
                vec!["- password: |", covered, covered, covered, "- c"],
            ),
            ("  token: >-\n    a\n  b", vec!["-   token: >-", covered, "-   b"]),
            ("password: # mine\n  hunter2\nc", vec![covered, covered, "- c"]),
            ("password: !!str |\n  hunter2\nc", vec![covered, covered, "- c"]),
            ("\"--password\",\n\"hunter2\",\n\"c\"", vec!["- \"--password\",", covered, "- \"c\""]),
            ("- --token\n- hunter2\n- c", vec!["- - --token", covered, "- - c"]),
            ("\"secret\": {\n  \"a\": 1\n}", vec!["- \"secret\": {", covered, "- }"]),
            ("password: hunter2", vec![covered]),
            ("Tokens and passwords are fine\nb", vec!["- Tokens and passwords are fine", "- b"]),
        ] {
            assert_eq!(lines(&Diff::of_text(text, None, &[])), shown, "{text}");
        }
    }

    #[test]
    fn what_looks_like_a_secret_is_covered() {
        let pgp =
            "a\n-----BEGIN PGP PRIVATE KEY BLOCK-----\nabc\n-----END PGP PRIVATE KEY BLOCK-----\nb";
        let shown = lines(&Diff::of_text(pgp, None, &[]));

        assert_eq!((shown.len(), shown.join("").matches(COVERED).count()), (5, 3), "{shown:?}");

        let key = "-----BEGIN PRIVATE KEY-----\nabc\ndef\n-----END PRIVATE KEY-----\nafter";
        let covered = format!("- {COVERED}");
        let covered = covered.as_str();

        for (text, shown) in [
            (key, vec![covered, covered, covered, covered, "- after"]),
            ("password: hunter2abc", vec![covered]),
            ("password:\nhunter2abc\nx", vec!["- password:", covered, "- x"]),
            ("it is s3cr here", vec![covered]),
            ("one\ntwo", vec![covered, covered]),
        ] {
            let diff = Diff::of_text(text, None, &["s3cr", "one\ntwo"]);

            assert_eq!(lines(&diff), shown, "{text}");
        }
    }
}
