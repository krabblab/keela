//! Instructions in a file that people write in, too, as the one part of it that belongs to Keela.

use crate::answers::SECTION_MARK;

/// One text from those of all setups, because a file has only one part. Without anything in them, there is none.
///
/// # Errors
///
/// Fails for a text with the mark of Keela in it.
pub fn write(path: &str, texts: &[String]) -> Result<Option<String>, String> {
    let texts: Vec<_> =
        texts.iter().map(|text| text.trim_matches('\n')).filter(|text| !text.is_empty()).collect();

    if texts.is_empty() {
        return Ok(None);
    }

    let text = format!("{}\n", texts.join("\n\n"));

    if text.contains(SECTION_MARK) {
        return Err(format!(
            "the instructions have `{SECTION_MARK}` in them, and Keela marks its own part of {path} with that. \
             Take it out"
        ));
    }

    Ok(Some(text))
}

/// The text of a file without the lines that Keela put around its part of it, when it has one.
pub fn read(text: &str) -> Option<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");

    let is_mark = |line: &str| {
        let inner =
            line.trim_end().strip_prefix(SECTION_MARK).and_then(|line| line.strip_suffix("-->"));

        inner.is_some_and(|inner| inner.starts_with(" begin ") || inner.starts_with(" end "))
    };

    let lines: Vec<_> = text.split('\n').filter(|line| !is_mark(line)).collect();
    let text = lines.join("\n");
    let text = text.trim_matches('\n');

    (!text.trim().is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_of_all_setups_are_one() {
        let write = |texts: &[&str]| {
            write("a.md", &texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>())
        };

        assert_eq!(write(&["\na\n", "", "b"]).unwrap().as_deref(), Some("a\n\nb\n"));
        assert_eq!(write(&["\n"]).unwrap(), None);
        assert!(write(&[SECTION_MARK]).is_err());
    }

    #[test]
    fn the_marks_are_no_part_of_the_text() {
        let text =
            format!("\u{feff}a\r\n{SECTION_MARK} begin x -->\r\nb\r\n{SECTION_MARK} end x -->\r\n");

        assert_eq!(read(&text).as_deref(), Some("a\nb"));
        assert_eq!(read("\n \n"), None);
    }
}
