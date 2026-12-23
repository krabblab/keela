use std::fmt;

/// The largest source file Keela reads.
///
/// Source is untrusted input, so its size is bounded before anything parses it. No file a
/// person writes comes close to this.
pub const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;

/// The byte order mark, which some editors put at the start of a file.
const MARK: char = '\u{feff}';

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SourceError {
    #[error(
        "{name} is {size} bytes, and Keela reads files up to {MAX_SOURCE_BYTES} bytes. \
         Split it into smaller files."
    )]
    TooLarge { name: String, size: usize },
}

/// One source file: its name and text, with the start of every line.
#[derive(Debug, Clone)]
pub struct Source {
    name: String,
    text: String,
    line_starts: Vec<usize>,
}

/// A place in a source file, counted from 1 as editors show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Source {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Result<Self, SourceError> {
        let name = name.into();
        let text = text.into();

        if text.len() > MAX_SOURCE_BYTES {
            return Err(SourceError::TooLarge { name, size: text.len() });
        }

        let after_newlines = text.match_indices('\n').map(|(index, _)| index + 1);
        let line_starts = std::iter::once(0).chain(after_newlines).collect();

        Ok(Self { name, text, line_starts })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line of a byte offset, counted from 1. It takes no longer on a very long line.
    pub fn line_of(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|start| *start <= offset.min(self.text.len()))
    }

    /// The position of a byte offset, with columns counted in characters rather than bytes.
    ///
    /// An offset past the end gives the end of the file, and one inside a character gives that
    /// character, so reporting an error can never fail itself.
    pub fn position(&self, offset: usize) -> Position {
        let offset = offset.min(self.text.len());
        let index = self.line_of(offset) - 1;
        let start = self.start_of(index);
        let line = &self.text[start..];
        let within = offset.saturating_sub(start);

        let before =
            line.char_indices().take_while(|(start, c)| start + c.len_utf8() <= within).count();

        Position { line: index + 1, column: before + 1 }
    }

    /// The text of a line counted from 1, without its line ending.
    pub fn line(&self, number: usize) -> Option<&str> {
        let index = number.checked_sub(1)?;

        if index >= self.line_starts.len() {
            return None;
        }

        let start = self.start_of(index);
        let end = self.line_starts.get(index + 1).copied().unwrap_or(self.text.len());
        let line = &self.text[start..end];
        let line = line.strip_suffix('\n').unwrap_or(line);

        Some(line.strip_suffix('\r').unwrap_or(line))
    }

    /// Where a line starts, without the byte order mark that no editor shows.
    fn start_of(&self, index: usize) -> usize {
        let mark = if index == 0 && self.text.starts_with(MARK) { MARK.len_utf8() } else { 0 };

        self.line_starts[index] + mark
    }
}

impl fmt::Display for Position {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.line, self.column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(text: &str) -> Source {
        Source::new("setup.keela", text).unwrap()
    }

    #[test]
    fn positions_count_lines_and_characters_from_one() {
        let source = source("agent a {\n  name = \"é!\"\n}\n");
        let bang = source.text().find('!').unwrap();

        assert_eq!(source.position(0).to_string(), "1:1");
        assert_eq!(source.position(10).to_string(), "2:1");
        assert_eq!(source.position(bang).to_string(), "2:12");
        assert_eq!(source.line_of(bang), 2);
    }

    #[test]
    fn a_position_inside_a_character_is_that_character() {
        let source = source("aé!");

        assert_eq!(source.position(1), Position { line: 1, column: 2 });
        assert_eq!(source.position(2), Position { line: 1, column: 2 });
        assert_eq!(source.position(3), Position { line: 1, column: 3 });
    }

    #[test]
    fn a_byte_order_mark_is_no_part_of_its_line() {
        let source = source("\u{feff}ab");

        assert_eq!(source.line(1), Some("ab"));
        assert_eq!(source.position(0), Position { line: 1, column: 1 });
        assert_eq!(source.position(3), Position { line: 1, column: 1 });
        assert_eq!(source.position(4), Position { line: 1, column: 2 });
    }

    #[test]
    fn a_position_past_the_end_is_the_end_of_the_file() {
        assert_eq!(source("ab").position(99), Position { line: 1, column: 3 });
        assert_eq!(source("ab\n").position(99), Position { line: 2, column: 1 });
        assert_eq!(source("").position(0), Position { line: 1, column: 1 });
    }

    #[test]
    fn lines_leave_out_unix_and_windows_endings() {
        let source = source("one\r\ntwo\n\nlast");

        assert_eq!(source.line(1), Some("one"));
        assert_eq!(source.line(2), Some("two"));
        assert_eq!(source.line(3), Some(""));
        assert_eq!(source.line(4), Some("last"));
        assert_eq!(source.line(0), None);
        assert_eq!(source.line(5), None);
    }

    #[test]
    fn a_file_over_the_limit_is_refused_with_its_name_and_a_fix() {
        let limit = "a".repeat(MAX_SOURCE_BYTES);
        let error = Source::new("big.keela", format!("{limit}a")).unwrap_err();

        assert!(Source::new("big.keela", limit).is_ok());

        assert_eq!(
            error.to_string(),
            "big.keela is 4194305 bytes, and Keela reads files up to 4194304 bytes. \
             Split it into smaller files."
        );
    }
}
