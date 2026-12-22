//! Shows the line of a mistake with a mark under it.

use std::fmt::Write;

use anstyle::Style;
use keela_syntax::{Source, Span};
use unicode_width::UnicodeWidthChar;

/// How much of a line is shown. A longer one is cut around the mistake.
const WIDTH: usize = 90;
/// How much of a long line stands before the mistake.
const BEFORE: usize = 30;

/// Returns a text without what would move the cursor, change colors, or reorder letters: it comes
/// from files that nobody checked.
pub fn printable(text: &str) -> String {
    text.chars().map(|c| if is_hidden(c) { char::REPLACEMENT_CHARACTER } else { c }).collect()
}

fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

pub fn draw(source: &Source, span: Span, mark: Style, dim: Style) -> String {
    let place = source.position(span.start);
    let end = source.position(span.end);

    let Some(line) = source.line(place.line) else { return String::new() };

    let length = line.chars().count();
    let from = (place.column - 1).min(length);

    // A mistake over several lines is marked to the end of its first one.
    let to = if end.line == place.line { (end.column - 1).min(length) } else { length };

    let skipped = if length > WIDTH { from.saturating_sub(BEFORE) } else { 0 };

    let shown = line.chars().skip(skipped).take(WIDTH);

    let mut text = String::new();
    let (mut before, mut under) = (0, 0);

    for (at, c) in shown.enumerate() {
        let at = skipped + at;

        let c = match c {
            '\t' => ' ',
            c if is_hidden(c) => char::REPLACEMENT_CHARACTER,
            c => c,
        };

        let width = c.width().unwrap_or(0);

        text.push(c);

        if at < from {
            before += width;
        } else if at < to {
            under += width;
        }
    }

    let begins = if skipped > 0 { "..." } else { "" };

    let ends = if length > skipped + WIDTH { "..." } else { "" };

    let number = place.line.to_string();
    let margin = number.len();
    let space = " ".repeat(begins.len() + before);
    let carets = "^".repeat(under.max(1));

    let mut out = String::new();

    let _ = writeln!(out, "  {dim}{number} |{dim:#} {begins}{}{ends}", text.trim_end());
    let _ = writeln!(out, "  {:margin$} {dim}|{dim:#} {space}{mark}{carets}{mark:#}", "");

    out
}
