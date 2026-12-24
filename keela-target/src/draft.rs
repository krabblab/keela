//! An export while a plugin puts it together.

use std::collections::{HashMap, HashSet};

use crate::describe::Description;
use crate::protocol::{Export, Left};
use crate::setup::Block;
use crate::values::{reason, shown};

/// What one file can have in the list. The rest is only counted, because nobody reads more, and a large file
/// could otherwise make an answer that Keela refuses as a whole.
const MOST_OF_A_FILE: usize = 100;

/// Which blocks can be in an export, and what is left out of it.
#[derive(Debug)]
pub struct Draft {
    target: Description,
    left: Vec<Left>,
    /// The kind and the name of each block, in small letters, because two with one name break an export.
    names: HashSet<(String, String)>,
}

impl Draft {
    pub fn new(target: Description) -> Self {
        Self { target, left: Vec::new(), names: HashSet::new() }
    }

    pub fn leave(&mut self, what: &str, why: &str) {
        self.left.push(Left { what: shown(what), why: reason(why) });
    }

    /// Notes what one file has beside its block.
    pub fn leave_all(&mut self, path: &str, parts: Vec<(String, String)>) {
        for (part, why) in parts {
            self.leave(&format!("{path}, {part}"), &why);
        }
    }

    /// Takes a block when Keela does, because one mistake would refuse all of them.
    pub fn take(&mut self, what: &str, block: Block) -> Option<Block> {
        let key = (block.kind.clone(), block.name.to_ascii_lowercase());

        let alone = Export { blocks: vec![block], left: Vec::new() };
        let mistakes = self.target.mistakes_in_export(&alone);

        if let Some(mistake) = mistakes.first() {
            self.leave(what, mistake);

            return None;
        }

        if !self.names.insert(key) {
            self.leave(what, "there is another one with this name");

            return None;
        }

        alone.blocks.into_iter().next()
    }

    /// Gives hooks a name that no other one has, because they have none there.
    pub fn named(&mut self, prefix: &str, hooks: Vec<Block>, what: &str) -> Vec<Block> {
        let mut found = Vec::new();

        for mut hook in hooks {
            // A name can be 64 letters long, and this leaves room for the event and its number.
            let prefix: String = prefix.chars().take(40).collect();
            let wanted = format!("{prefix}{}", hook.name);

            let others = (2..).map(|number| format!("{wanted}_{number}"));

            let is_free = |name: &String| {
                !self.names.contains(&("hook".to_owned(), name.to_ascii_lowercase()))
            };

            hook.name = std::iter::once(wanted.clone())
                .chain(others)
                .find(is_free)
                .expect("there is always another number");

            found.extend(self.take(&format!("{what}, `hooks`"), hook));
        }

        found
    }

    /// What is left out, in order. Behind that, each file with too much of it says how much more there is.
    pub fn into_left(self) -> Vec<Left> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut files = Vec::new();
        let mut found = Vec::new();

        for left in self.left {
            let (file, _) = left.what.split_once(", ").unwrap_or((&left.what, ""));

            let count = match counts.get_mut(file) {
                Some(count) => count,

                None => {
                    files.push(file.to_owned());
                    counts.entry(file.to_owned()).or_default()
                }
            };

            *count += 1;

            if *count <= MOST_OF_A_FILE {
                found.push(left);
            }
        }

        for file in files {
            if let Some(more @ 1..) = counts[&file].checked_sub(MOST_OF_A_FILE) {
                found.push(Left {
                    what: format!("{file}, {more} more"),
                    why: "there is too much in this file to list all of it".to_owned(),
                });
            }
        }

        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_very_much_in_it_is_counted_behind_the_others() {
        let target = Description {
            name: "desk".to_owned(),
            title: "Desk".to_owned(),
            version: "1".to_owned(),
            features: Vec::new(),
            options: Vec::new(),
            places: Vec::new(),
            reads: Vec::new(),
        };

        let mut draft = Draft::new(target);

        for number in 0..5_000 {
            draft.leave_all("a.toml", vec![(format!("`k{number}`"), "x".to_owned())]);
        }

        draft.leave("b.toml", "y");

        let left = draft.into_left();
        let shown: Vec<_> = left.iter().map(|left| &*left.what).collect();

        assert_eq!(shown.len(), 102);
        assert_eq!(shown[99..], ["a.toml, `k99`", "b.toml", "a.toml, 4900 more"]);
    }
}
