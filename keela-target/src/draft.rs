//! An export while a plugin puts it together.

use std::collections::HashSet;

use crate::describe::Description;
use crate::protocol::{Export, Left};
use crate::setup::Block;
use crate::values::{reason, shown};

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

    pub fn into_left(self) -> Vec<Left> {
        self.left
    }
}
