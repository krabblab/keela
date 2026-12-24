//! Shows the line of a mistake with a mark under it.

use std::fmt::Write;

use anstyle::Style;
use keela_host::is_hidden;
use keela_syntax::{Source, Span};
use unicode_width::UnicodeWidthChar;

/// How much of a line is shown. A longer one is cut around the mistake.
const WIDTH: usize = 90;
/// How much of a long line stands before the mistake.
const BEFORE: usize = 30;

pub fn draw(source: &Source, span: Span, mark: Style, dim: Style) -> String {
    let place = source.position(span.start);
    let end = source.position(span.end);

    let Some(line) = source.line(place.line) else { return String::new() };

    if can_hold_secret(source, place.line) || can_hold_login(line) {
        return String::new();
    }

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

/// Whether somebody may have written a secret itself into this line, where its name belongs. No
/// mistake on such a line shows it, because the picture would end up in logs.
fn can_hold_secret(source: &Source, line: usize) -> bool {
    const WORD: &str = "secret";

    let text = source.text();

    text.match_indices(WORD).any(|(start, _)| {
        let rest = &text[start + WORD.len()..];

        let Some(inside) = rest.trim_start().strip_prefix('(') else {
            return false;
        };

        let ends = inside.find(')').unwrap_or(inside.len());
        let end = text.len() - inside.len() + ends;

        !is_quoted_name(inside[..ends].trim())
            && (source.line_of(start)..=source.line_of(end)).contains(&line)
    })
}

/// Whether an address in this line can have a password or a token. Only the name of a user alone before a
/// host for SSH, as in `ssh://git@github.com`, says nothing.
fn can_hold_login(line: &str) -> bool {
    line.split('"').any(|text| text.match_indices('@').any(|(at, _)| is_login(&text[..at])))
}

/// Whether what stands before an `@` can be more than the name of a user.
fn is_login(before: &str) -> bool {
    match before.rsplit_once("://") {
        // An encoded sign can be the colon before a password.
        Some((scheme, user)) => !scheme.ends_with("ssh") || user.contains([':', '%']),

        // Without a scheme, or with half of one, it is one word, and other text can have these signs, too.
        None => before
            .rsplit(char::is_whitespace)
            .next()
            .is_some_and(|word| word.contains(':') || word.contains("//")),
    }
}

/// Whether this is a name such as `"API_TOKEN"`, which everybody may see.
fn is_quoted_name(text: &str) -> bool {
    let name = text.strip_prefix('"').and_then(|text| text.strip_suffix('"'));

    let is_plain = |byte: u8| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_';

    name.is_some_and(|name| name.bytes().all(is_plain))
}
