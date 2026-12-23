//! Leaves only what a target has, so that no plugin has to look for what it does not know.

use crate::describe::Description;
use crate::setup::{Block, Field, Value};
use crate::verify::is_permission;

/// The blocks as one target gets them, once they were compared with it. What it has nothing for is
/// gone, because the source says that it may be.
pub fn only_for(blocks: &[Block], target: &Description) -> Vec<Block> {
    blocks.iter().filter_map(|block| reduced(block, target)).collect()
}

fn reduced(block: &Block, target: &Description) -> Option<Block> {
    let fields = block.fields.iter().filter(|field| field.name != "targets");
    let fields = fields.filter_map(|field| reduced_field(block, field, target)).collect();
    let left = Block { fields, ..block.clone() };

    (!is_without_tools(block, &left)).then_some(left)
}

/// Whether a hook was for some tools, and the target has none of them. An empty list could be taken for
/// every tool.
fn is_without_tools(whole: &Block, left: &Block) -> bool {
    whole.kind == "hook"
        && whole.words("tools").next().is_some()
        && left.words("tools").next().is_none()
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

    Some(Field { value, is_optional: false, ..field.clone() })
}
