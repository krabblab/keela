//! What somebody changed after Keela wrote it, for people to look at before they choose.
//!
//! Anybody can have written it, so a difference is short, has nothing that moves a cursor, and shows a
//! value only where the setup has one that is no secret.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Display, Formatter};

use keela_target::{Format, Value, is_hidden, is_suspect};

use crate::ownership::Part;
use crate::plan::Action;
use crate::shared::{Tree, whole};

/// More than somebody reads in a plan. The file has all of it.
const MOST_LINES: usize = 40;

const MOST_LETTERS: usize = 200;

/// Longer than what follows the name of a secret, so none is shown because its end is far away.
const MOST_READ: usize = 10_000;

/// Finding what two texts have in common takes as many steps as their lines multiplied.
const MOST_STEPS: usize = 1_000_000;

const COVERED: &str = "[not shown]";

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

            Some(Wanted { format, value, places }) => {
                let real = &whole(format, value, value_of);
                let shown = &whole(format, value, &named);
                let places: Vec<_> = places.iter().map(Vec::as_slice).collect();

                comparison.compare(&name, found, Pair { real, shown }, &places);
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
    /// The places in the entry that have a secret of the setup, or had one when Keela wrote it.
    pub places: &'v BTreeSet<Vec<String>>,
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
    /// has one in the same place. `places` lead from here to what is never shown.
    fn compare(&mut self, name: &Name<'_>, found: &Tree, wanted: Pair<'_>, places: &[&[String]]) {
        if found.is_same(wanted.real) {
            return;
        }

        let is_secret = places.iter().any(|place| place.is_empty());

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

                    let inside = places.iter().filter_map(|place| match place.split_first() {
                        Some((first, rest)) => (first == key).then_some(rest),
                        None => Some(*place),
                    });

                    self.compare(&name, value, *wanted, &inside.collect::<Vec<_>>());
                }

                let there: HashSet<_> = found.iter().map(|(key, _)| key).collect();

                for (key, value) in shown.iter().filter(|(key, _)| !there.contains(key)) {
                    self.all(true, &name.key(key), value, true);
                }
            }

            (Tree::List(found), Tree::List(real), Tree::List(shown))
                if found.len() == real.len() =>
            {
                // A key is often the word after its name, as in `--token abc`.
                let words: Vec<_> = found.iter().filter_map(Tree::as_text).collect();
                let is_secret = is_secret || is_suspect(&words.join(" "));
                let places: &[&[String]] = if is_secret { &[&[]] } else { &[] };

                let wanted = real.iter().zip(shown);

                for (index, (found, (real, shown))) in found.iter().zip(wanted).enumerate() {
                    self.compare(&name.index(index), found, Pair { real, shown }, places);
                }
            }

            _ => {
                let is_single = found.as_text().is_some() && wanted.shown.as_text().is_some();

                self.all(false, name, found, is_single && !is_secret);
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

                self.diff.push(is_new, || line_of(&name.to_string(), tree, is_shown, secrets));
            }
        }
    }
}

/// One value with its name, or without what nobody should see.
fn line_of(name: &str, tree: &Tree, is_shown: bool, secrets: &[&str]) -> String {
    let value = match tree {
        Tree::Map(_) => "{}".to_owned(),
        Tree::List(_) => "[]".to_owned(),
        Tree::Text(text) => format!("\"{text}\""),
        Tree::Plain(text) => text.clone(),
    };

    // Somebody can have put it where a name has to be.
    let name = if is_covered(name, secrets) { COVERED } else { name };

    let line = format!("{name} = {value}");

    if is_shown && !is_covered(&line, secrets) { line } else { format!("{name} = {COVERED}") }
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
    is_suspect(beginning(text)) || secrets.iter().any(|secret| text.contains(secret))
}

/// As much of a text as can say something about the letters that are shown.
fn beginning(text: &str) -> &str {
    text.char_indices().nth(MOST_READ).map_or(text, |(end, _)| &text[..end])
}

/// The lines of a text, and which of them nobody should see.
#[derive(Default)]
struct Side<'t> {
    lines: Vec<&'t str>,
    /// The lines inside of a private key or of a secret with several lines.
    covered: Vec<bool>,
    secrets: &'t [&'t str],
}

impl<'t> Side<'t> {
    fn new(text: &'t str, secrets: &'t [&'t str]) -> Self {
        let lines: Vec<_> = text.split('\n').collect();
        let mut is_key = false;

        let mut covered: Vec<_> = lines
            .iter()
            .map(|line| {
                let was_key = is_key;

                if line.contains("PRIVATE KEY-----") {
                    is_key = line.contains("BEGIN") && !line.contains("-----END");
                }

                was_key || is_key
            })
            .collect();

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
        let before = index.checked_sub(1).map(|before| self.lines[before]);

        // A value can be on the line after its name.
        let is_value = before
            .is_some_and(|before| !is_suspect(before) && is_suspect(&format!("{before}\n{line}")));

        if self.covered[index] || is_value || is_covered(line, self.secrets) {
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
    let mut shown = String::new();

    for letter in text.chars().take(MOST_LETTERS) {
        if is_hidden(letter) {
            shown.extend(letter.escape_debug());
        } else {
            shown.push(letter);
        }
    }

    match text.chars().count().saturating_sub(MOST_LETTERS) {
        0 => shown,
        more => format!("{shown} [{more} more letters]"),
    }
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
        let start = std::time::Instant::now();

        // Each of these has the long name before its own.
        let many = (0..200_000).map(|key| (key.to_string(), Tree::Plain("1".to_owned())));
        let found = Tree::Map(vec![("x".repeat(1_000_000), Tree::Map(many.collect()))]);
        let value = &Value::Map(Vec::new());
        let places = &BTreeSet::new();

        for wanted in [None, Some(Wanted { format: Format::Json, value, places })] {
            let diff = Diff::of_entry(&[], &found, wanted, &|_| String::new(), &[]);

            assert_eq!((diff.lines.len(), diff.more), (MOST_LINES, 200_000 - MOST_LINES));
        }

        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn nothing_in_a_text_can_steer_a_terminal() {
        let diff = Diff::of_text("\u{1b}[2J\tgone\r\u{202e}x\u{9b}2J", None, &[]);

        assert_eq!(lines(&diff), ["- \\u{1b}[2J\\tgone\\r\\u{202e}x\\u{9b}2J"]);
    }

    #[test]
    fn what_looks_like_a_secret_is_covered() {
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
