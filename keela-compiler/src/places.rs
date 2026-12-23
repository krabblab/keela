//! Lines and columns, for very many places at once.

use keela_types::Checked;

/// How many bytes are between two places whose column is known. Without them, each question about a
/// line of a megabyte would count its characters from the start.
const STEP: usize = 1024;

pub(crate) struct Places<'p> {
    files: Vec<File<'p>>,
}

struct File<'p> {
    text: &'p str,
    /// Every so often, an offset with its line and column.
    known: Vec<(usize, u32, u32)>,
}

impl<'p> Places<'p> {
    pub fn new(checked: &Checked<'p>) -> Self {
        let files = (0..checked.project().files()).map(|file| {
            let text = checked.source(file).text();

            // The mark at the start of a file is no character that an editor shows.
            let start = text.len() - text.trim_start_matches('\u{feff}').len();
            let mut known = vec![(start, 1, 1)];
            let (mut line, mut column) = (1, 1);

            for (offset, character) in text.char_indices().filter(|(offset, _)| *offset >= start) {
                if offset >= known[known.len() - 1].0 + STEP {
                    known.push((offset, line, column));
                }

                (line, column) = after(character, line, column);
            }

            File { text, known }
        });

        Self { files: files.collect() }
    }

    /// The line and the column of an offset, both counted from 1.
    pub fn find(&self, file: usize, offset: usize) -> (u32, u32) {
        let File { text, known } = &self.files[file];
        let index = known.partition_point(|(start, ..)| *start <= offset).saturating_sub(1);
        let (start, line, column) = known[index];
        let between = text.get(start..offset).unwrap_or_default();

        between.chars().fold((line, column), |(line, column), next| after(next, line, column))
    }
}

fn after(character: char, line: u32, column: u32) -> (u32, u32) {
    if character == '\n' { (line + 1, 1) } else { (line, column + 1) }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use keela_types::{Project, checked};

    use super::*;

    #[test]
    fn every_place_is_the_one_that_errors_show() {
        let long = "ä".repeat(3000);
        let text = format!("\u{feff}const a = \"{long}\"\nconst b = \"{long}\"\n");
        let files = HashMap::from([("main".to_owned(), text.clone())]);
        let project = Project::load(&files, "main").unwrap();
        let checked = checked(&project).unwrap();
        let places = Places::new(&checked);

        for (offset, _) in text.char_indices().skip(1).step_by(97) {
            let wanted = project.source(0).unwrap().position(offset);

            assert_eq!(places.find(0, offset), (wanted.line as u32, wanted.column as u32));
        }
    }
}
