//! Leaves only what a target has, so that no plugin has to look for what it does not know.

use crate::describe::Description;
use crate::setup::{Block, Field, Place, Value};
use crate::verify::is_permission;

/// The blocks as one target gets them, once they were compared with it. What it has nothing for is
/// gone, and whoever applies the setup heard of it.
pub fn only_for(blocks: &[Block], target: &Description) -> Vec<Block> {
    blocks.iter().filter_map(|block| reduced(block, target)).collect()
}

fn reduced(block: &Block, target: &Description) -> Option<Block> {
    if gap_in(block, target).is_some() {
        return None;
    }

    let fields = block.fields.iter().filter(|field| field.name != "targets");
    let fields = fields.filter_map(|field| reduced_field(block, field, target)).collect();

    Some(Block { fields, ..block.clone() })
}

/// Why a block would do nothing on a target, or something else than it says. All of it stays away then.
pub(crate) struct Gap {
    /// Where the field stands that the target has nothing for, or the block when none does.
    pub place: Place,
    /// What follows the name of the block.
    pub why: String,
}

pub(crate) fn gap_in(block: &Block, target: &Description) -> Option<Gap> {
    let kind = block.kind.as_str();

    // One that would be empty there is still a block, and not every plugin takes it. A setup is never empty,
    // because it can bring the program.
    let is_known = kind == "setup"
        || block.field(&target.name).is_some()
        || target.features.iter().any(|feature| feature.of == kind);

    if !is_known {
        let field = block.fields.iter().find(|field| field.name != "targets");
        let place = field.map_or(block.place, |field| field.place);

        return Some(Gap { place, why: "because it takes no block of this kind".to_owned() });
    }

    for field in block.fields.iter().filter(|field| is_needed(kind, &field.name)) {
        let name = &field.name;

        let Some(feature) = target.feature(kind, name) else {
            return Some(Gap { place: field.place, why: format!("which needs `{name}`") });
        };

        if let (Some(known), Value::Text(word)) = (&feature.words, &field.value)
            && !known.contains(word)
        {
            return Some(Gap {
                place: field.place,
                why: format!("which needs `{}` in `{name}`", said(word)),
            });
        }
    }

    match kind {
        // Without its tools it could be taken for one that runs with every tool.
        "hook" => {
            let field = block.field("tools")?;
            let words = target.feature(kind, "tools").map(|feature| feature.words.as_deref());

            let is_left = |word: &str| match words {
                Some(Some(known)) => known.iter().any(|one| one == word),
                Some(None) => true,
                None => false,
            };

            let is_empty =
                block.words("tools").next().is_some() && !block.words("tools").any(is_left);

            is_empty.then(|| Gap {
                place: field.place,
                why: "which has no tool left to run for".to_owned(),
            })
        }

        // It would work, and nobody would get its answer.
        "schedule" => {
            let field = block.field("channels")?;
            let lost =
                block.listed("channels").find(|channel| gap_in(channel, target).is_some())?;
            let why = format!("whose channel `{}` is not there", lost.name);

            Some(Gap { place: field.place, why })
        }

        _ => None,
    }
}

/// A word of a setup as it can stand in a line of Keela, where it can neither end its quotes nor fill the screen.
pub(crate) fn said(word: &str) -> String {
    const MOST: usize = 60;

    let word = word.replace('`', "'");

    if word.chars().count() <= MOST {
        return word;
    }

    word.chars().take(MOST).chain("...".chars()).collect()
}

/// Whether a block means nothing without this field.
pub(crate) fn is_needed(kind: &str, field: &str) -> bool {
    matches!(
        (kind, field),
        ("hook", "on" | "run")
            | ("mcp", "run" | "url")
            | ("skill", "description" | "instructions")
            | ("channel", "platform")
            | ("schedule", "cron" | "instructions")
    )
}

fn reduced_field(block: &Block, field: &Field, target: &Description) -> Option<Field> {
    let value = match &field.value {
        Value::Block(inner) if is_permission(&inner.kind) => {
            let of = format!("{}.{}", block.kind, inner.kind);
            let known = inner.fields.iter().filter_map(|field| known(&of, field, target));

            Value::Block(Block { fields: known.collect(), ..inner.clone() })
        }

        // It is for one target alone.
        Value::Block(inner) => return (inner.kind == target.name).then(|| field.clone()),

        _ => return known(&block.kind, field, target),
    };

    Some(Field { value, ..field.clone() })
}

/// The part of a field that the target has something for.
fn known(of: &str, field: &Field, target: &Description) -> Option<Field> {
    let words = &target.feature(of, &field.name)?.words;
    let is_known = |word: &str| words.as_ref().is_none_or(|words| words.iter().any(|w| w == word));

    let value = match &field.value {
        Value::Text(word) if !is_known(word) => return None,

        // An empty list stays, because without one there could be no limit at all.
        Value::List(items) => {
            let items = items.iter().filter_map(|item| match item {
                Value::Block(inner) => reduced(inner, target).map(Value::Block),
                Value::Text(word) => is_known(word).then(|| item.clone()),
                _ => Some(item.clone()),
            });

            Value::List(items.collect())
        }

        value => value.clone(),
    };

    Some(Field { value, ..field.clone() })
}
