//! An export while a plugin puts it together.

use std::collections::{HashMap, HashSet};

use crate::describe::Description;
use crate::protocol::{Export, Left};
use crate::setup::Block;
use crate::values::{reason, shown};

/// How many parts of one file the list has for one reason. The others are counted, because a large file could
/// otherwise make an answer that Keela refuses as a whole.
const MOST_OF_A_KIND: usize = 100;

/// How many of each kind stand before everything else, so that many of one kind never push the others out of what
/// people read.
const FIRST_OF_A_KIND: usize = 5;

/// How many parts all files together have in the list.
const MOST_LISTED: usize = 5_000;

/// Which blocks can be in an export, and what is left out of it.
#[derive(Debug)]
pub struct Draft {
    target: Description,
    /// The reasons that only say that a setup has no field for something.
    plain: &'static [&'static str],
    left: Vec<Left>,
    /// The kind and the name of each block, in small letters, because two with one name break an export.
    names: HashSet<(String, String)>,
}

impl Draft {
    /// `plain` has the reasons that say nothing more than that a setup has no field for something. Only what is
    /// left out for one of these can end up as a number.
    pub fn new(target: Description, plain: &'static [&'static str]) -> Self {
        Self { target, plain, left: Vec::new(), names: HashSet::new() }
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

    /// What is left out. What has a reason of its own comes first, because it can be a limit, a command, or a
    /// secret. Where there is too much of that to name, this says so before anything else.
    pub fn into_left(self) -> Vec<Left> {
        let (plain, named): (Vec<_>, Vec<_>) =
            self.left.into_iter().partition(|left| self.plain.contains(&&*left.why));

        let mut room = MOST_LISTED;

        let (first, others, more) = listed(named, &mut room);
        let (plain, rest, uncounted) = listed(plain, &mut room);

        let alarms = more.into_iter().map(|(file, count, why)| Left {
            what: format!("{file}, {count} MORE THAT ARE NOT NAMED"),
            why: reason(&format!("look into the file yourself. The first of them: {why}")),
        });

        let counts = uncounted
            .into_iter()
            .map(|(file, count, why)| Left { what: format!("{file}, {count} more"), why });

        alarms.chain(first).chain(others).chain(plain).chain(rest).chain(counts).collect()
    }
}

/// A file, how many parts of it are not in the list, and why the first of them is left out.
type More = (String, usize, String);

/// The first parts of each kind, the others, and how many there are beyond that.
fn listed(all: Vec<Left>, room: &mut usize) -> (Vec<Left>, Vec<Left>, Vec<More>) {
    let mut counts: HashMap<(String, String), usize> = HashMap::new();
    let mut places: HashMap<(String, String), usize> = HashMap::new();

    let mut first = Vec::new();
    let mut others = Vec::new();
    let mut more: Vec<More> = Vec::new();

    for left in all {
        let (file, _) = left.what.split_once(", ").unwrap_or((&left.what, ""));
        let kind = (file.to_owned(), kind(&left.why));
        let count = counts.entry(kind.clone()).or_default();

        *count += 1;

        if *count > MOST_OF_A_KIND || *room == 0 {
            // Without room, one line for each file has to be enough.
            let kind = if *room == 0 { (kind.0, String::new()) } else { kind };

            let place = *places.entry(kind.clone()).or_insert_with(|| {
                more.push((kind.0, 0, left.why));
                more.len() - 1
            });

            more[place].1 += 1;
            continue;
        }

        *room -= 1;

        if *count <= FIRST_OF_A_KIND { first.push(left) } else { others.push(left) }
    }

    (first, others, more)
}

/// A reason without the names in it, so that ten thousand names are still one reason.
fn kind(why: &str) -> String {
    let outside = |text: &str, mark: char| text.split(mark).step_by(2).collect::<String>();

    outside(&outside(why, '`'), '"')
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: &str = "nothing for it";

    fn draft() -> Draft {
        let target = Description {
            name: "desk".to_owned(),
            title: "Desk".to_owned(),
            version: "1".to_owned(),
            features: Vec::new(),
            options: Vec::new(),
            places: Vec::new(),
            reads: Vec::new(),
            hiding: Vec::new(),
            locks: Vec::new(),
            programs: Vec::new(),
            takes: None,
            install: None,
            by_hand: None,
            moved_by: Vec::new(),
        };

        Draft::new(target, &[PLAIN])
    }

    fn leave_many(draft: &mut Draft, file: &str, count: usize, why: impl Fn(usize) -> String) {
        let parts = (0..count).map(|number| (format!("`k{number}`"), why(number)));

        draft.leave_all(file, parts.collect());
    }

    fn whats(left: &[Left]) -> Vec<&str> {
        left.iter().map(|left| &*left.what).collect()
    }

    #[test]
    fn what_has_a_reason_of_its_own_is_named_before_all_that_is_plain() {
        let mut draft = draft();

        leave_many(&mut draft, "a.toml", 5_000, |_| PLAIN.to_owned());
        draft.leave("a.toml, `sandbox`", "no project can have it");
        draft.leave("b.toml", PLAIN);
        draft.leave("a.toml, `notify`", "it runs a command");

        let left = draft.into_left();
        let shown = whats(&left);

        assert_eq!(shown[..3], ["a.toml, `sandbox`", "a.toml, `notify`", "a.toml, `k0`"]);
        assert_eq!(shown[101..], ["a.toml, `k98`", "a.toml, `k99`", "a.toml, 4900 more"]);
        assert!(shown.contains(&"b.toml"));
        assert_eq!(shown.len(), 104);
    }

    #[test]
    fn too_much_with_a_reason_is_said_aloud() {
        let mut draft = draft();

        leave_many(&mut draft, "a.toml", 5_000, |number| format!("it has `x{number}` in it"));
        draft.leave("a.toml, `notify`", "it runs a command");

        let left = draft.into_left();

        assert_eq!(left[0].what, "a.toml, 4900 MORE THAT ARE NOT NAMED");

        assert_eq!(
            left[0].why,
            "look into the file yourself. The first of them: it has `x100` in it"
        );

        // Many of one kind do not hide the only one of another.

        assert_eq!(whats(&left)[5..8], ["a.toml, `k4`", "a.toml, `notify`", "a.toml, `k5`"]);
        assert_eq!(left.len(), 102);
    }

    #[test]
    fn very_many_reasons_have_an_end_too() {
        let mut draft = draft();

        for file in ["a.toml", "b.toml"] {
            leave_many(&mut draft, file, 100, |number| "x".repeat(number));

            for number in 0..100 {
                leave_many(&mut draft, file, 60, |_| format!("reason {number}"));
            }
        }

        let left = draft.into_left();

        assert!((5_000..5_010).contains(&left.len()), "{}", left.len());
        assert_eq!(left[0].what, "a.toml, 1100 MORE THAT ARE NOT NAMED");
        assert_eq!(left[1].what, "b.toml, 6100 MORE THAT ARE NOT NAMED");
    }
}
