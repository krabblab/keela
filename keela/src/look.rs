//! How Keela looks in a terminal: titles, trees, marks, and the space between groups. DESIGN.md has the
//! rules, and COPYWRITING.md the words.

use std::{env, fmt};

use anstyle::{Ansi256Color, Color, RgbColor, Style};

/// The brand color that can be read on dark and on light ground, so nothing has to know which one is there.
pub const ACCENT: Accent = Accent;

/// Looks at the terminal whenever it is written. One that knows only 256 colors, such as the Terminal of
/// macOS before version 26, may read the numbers of any other color as something else.
pub struct Accent;

impl fmt::Display for Accent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let says = env::var("COLORTERM").unwrap_or_default();

        // Every console of Windows that shows colors knows all of them, and none says so.
        fmt::Display::fmt(&accent(cfg!(windows) || knows_every_color(&says)), formatter)
    }
}

fn knows_every_color(says: &str) -> bool {
    matches!(says, "truecolor" | "24bit")
}

fn accent(has_every_color: bool) -> Style {
    let color = if has_every_color {
        Color::Rgb(RgbColor(44, 145, 134))
    } else {
        // `#008787` is the nearest of the 256.
        Color::Ansi256(Ansi256Color(30))
    };

    Style::new().fg_color(Some(color)).bold()
}

pub const BOLD: Style = Style::new().bold();
pub const DIM: Style = Style::new().dimmed();

/// The name in the letters of ANSI Shadow.
pub const BANNER: &str = "\
██╗  ██╗███████╗███████╗██╗      █████╗
██║ ██╔╝██╔════╝██╔════╝██║     ██╔══██╗
█████╔╝ █████╗  █████╗  ██║     ███████║
██╔═██╗ ██╔══╝  ██╔══╝  ██║     ██╔══██║
██║  ██╗███████╗███████╗███████╗██║  ██║
╚═╝  ╚═╝╚══════╝╚══════╝╚══════╝╚═╝  ╚═╝";

/// One thing in a tree, with what belongs to it.
#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub label: String,
    pub inside: Vec<Branch>,
}

impl Branch {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), inside: Vec::new() }
    }

    pub fn with(label: impl Into<String>, inside: impl IntoIterator<Item = String>) -> Self {
        Self { label: label.into(), inside: inside.into_iter().map(Self::new).collect() }
    }
}

/// A line above a group.
pub fn title(text: &str) -> String {
    format!("{ACCENT}▌ {text}{ACCENT:#}\n")
}

/// The same lines with the color of the brand for what stands between two backticks. A line that has a style
/// already stays as it is, because the end of one would end the other, too.
pub fn code(text: &str) -> String {
    let line = |line: &str| if line.contains('\u{1b}') { line.to_owned() } else { coded(line) };

    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

fn coded(text: &str) -> String {
    let parts = text.split('`').enumerate();

    // An odd number of backticks is no pair, so nothing can be said about the last one.
    if !text.matches('`').count().is_multiple_of(2) {
        return text.to_owned();
    }

    let part = |(at, part): (usize, &str)| {
        if at % 2 == 1 { format!("{ACCENT}`{part}`{ACCENT:#}") } else { part.to_owned() }
    };

    parts.map(part).collect()
}

/// A line about something that is done.
pub fn done(text: &str) -> String {
    format!("{ACCENT}✓{ACCENT:#} {text}")
}

/// A title with the tree that belongs to it, or nothing when there is nothing in it.
pub fn listing(head: &str, branches: &[Branch]) -> String {
    if branches.is_empty() { String::new() } else { title(head) + &tree(branches) }
}

/// A tree in which a blank line follows each branch with something inside, so that it reads as a block.
pub fn tree(branches: &[Branch]) -> String {
    let mut text = String::new();

    grow(&mut text, "", branches);

    text
}

fn grow(text: &mut String, before: &str, branches: &[Branch]) {
    for (at, Branch { label, inside }) in branches.iter().enumerate() {
        let is_last = at + 1 == branches.len();
        let (fork, rail) = if is_last { ("└─", "   ") } else { ("├─", "│  ") };

        text.push_str(&format!("{DIM}{before}{fork}{DIM:#} {label}\n"));

        grow(text, &format!("{before}{rail}"), inside);

        if !is_last && !inside.is_empty() {
            // Inside of another branch its line goes on, or the tree would fall apart.
            text.push_str(&if before.is_empty() {
                "\n".to_owned()
            } else {
                format!("{DIM}{}{DIM:#}\n", before.trim_end())
            });
        }
    }
}

/// The same branches, with everything about one thing below it once.
pub fn gather(branches: impl IntoIterator<Item = Branch>) -> Vec<Branch> {
    let mut all: Vec<Branch> = Vec::new();

    for branch in branches {
        match all.iter_mut().find(|one| one.label == branch.label) {
            Some(one) => one.inside.extend(branch.inside),
            None => all.push(branch),
        }
    }

    all
}

/// Groups with a blank line between them. An empty one leaves no trace.
pub fn groups(groups: impl IntoIterator<Item = String>) -> String {
    let groups = groups.into_iter().map(|group| group.trim_matches('\n').to_owned());
    let groups: Vec<_> = groups.filter(|group| !group.is_empty()).collect();

    if groups.is_empty() { String::new() } else { groups.join("\n\n") + "\n" }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> String {
        anstream::adapter::strip_str(text).to_string()
    }

    #[test]
    fn a_branch_with_something_inside_reads_as_a_block() {
        let inner = Branch::with("b", ["1".to_owned(), "2".to_owned()]);
        let outer = Branch { label: "c".to_owned(), inside: vec![inner.clone(), Branch::new("d")] };
        let shown = plain(&tree(&[Branch::new("a"), inner, outer]));

        assert_eq!(
            shown,
            "├─ a\n├─ b\n│  ├─ 1\n│  └─ 2\n\n└─ c\n   ├─ b\n   │  ├─ 1\n   │  └─ 2\n\n   └─ d\n"
        );
    }

    #[test]
    fn what_belongs_to_one_thing_stands_below_it_once() {
        let [first, other, second] = [("a", "1"), ("b", "2"), ("a", "3")]
            .map(|(label, inside)| Branch::with(label, [inside.to_owned()]));

        assert_eq!(
            plain(&tree(&gather([first, other, second]))),
            "├─ a\n│  ├─ 1\n│  └─ 3\n\n└─ b\n   └─ 2\n"
        );
    }

    #[test]
    fn only_a_pair_of_backticks_makes_a_command() {
        assert_eq!(code("a `b` c"), format!("a {ACCENT}`b`{ACCENT:#} c"));

        for same in ["a `b c", "\u{1b}[1ma `b`\u{1b}[0m", ""] {
            assert_eq!(code(same), same);
        }
    }

    #[test]
    fn groups_have_one_blank_line_between_them() {
        let some = ["one\n", "", "\ntwo\n\n", "\n"].map(str::to_owned);

        assert_eq!(groups(some), "one\n\ntwo\n");
        assert_eq!(groups([String::new()]), "");
        assert_eq!(listing("Nothing", &[]), "");
    }

    #[test]
    fn every_row_of_the_banner_fits_its_width() {
        assert!(BANNER.lines().all(|row| row.chars().count() <= 40));
        assert_eq!(BANNER.lines().count(), 6);
    }
}
