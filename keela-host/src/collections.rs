//! What a List and a Map can do.

use std::sync::{Arc, PoisonError};

use wasmtime::Linker;

use crate::operations::{MODULE, equal, int, items, word};

use crate::state::{
    Host, Outcome, Ref, State, depth_over, hold, list, list_node, node, option, parts, reserve,
    spend, take, text_in, wrong,
};

use crate::texts::{hold_text, make_room};
use crate::tree::Tree;
use crate::value::{List, Node, Text, Value};

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    lists(linker)?;
    maps(linker)
}

fn lists(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(MODULE, "list", |mut host: Host<'_>, count: u32| {
        let items = parts(&mut host, count)?;
        let whole = list(&mut host, items)?;

        hold(&mut host, whole)
    })?;

    // A list with more at its end.
    linker.func_wrap(MODULE, "list_more", |mut host: Host<'_>, whole: Ref, count: u32| {
        let mut whole = list_in(&host, whole)?;

        for item in parts(&mut host, count)? {
            whole = add(&mut host, &whole, item)?;
        }

        hold(&mut host, Value::List(whole))
    })?;

    // Puts the items aside, for something that takes them from there.
    linker.func_wrap(MODULE, "spread", |mut host: Host<'_>, whole: Ref| {
        let items = items(&mut host, whole)?;

        host.data_mut().parts.extend(items.into_iter().rev());

        Ok(())
    })?;

    linker.func_wrap(MODULE, "range", |mut host: Host<'_>, first: i64, last: i64| {
        let count = if first > last { 0 } else { last.abs_diff(first).saturating_add(1) };

        let count = usize::try_from(count).unwrap_or(usize::MAX);

        spend(&mut host, count)?;
        reserve(&mut host, count.saturating_mul(size_of::<Value>()))?;

        let numbers = list(&mut host, (first..=last).map(Value::Int).collect())?;

        hold(&mut host, numbers)
    })?;

    linker.func_wrap(MODULE, "list_length", |host: Host<'_>, whole: Ref| {
        Ok(list_in(&host, whole)?.of.length as i64)
    })?;

    linker.func_wrap(MODULE, "list_item", |mut host: Host<'_>, whole: Ref, index: i64| {
        let item = item(&host, whole, index)?;

        hold(&mut host, item)
    })?;

    linker.func_wrap(MODULE, "list_item_int", |host: Host<'_>, whole: Ref, index: i64| {
        int(&item(&host, whole, index)?)
    })?;

    linker.func_wrap(MODULE, "list_item_word", |host: Host<'_>, whole: Ref, index: i64| {
        word(&item(&host, whole, index)?)
    })?;

    linker.func_wrap(MODULE, "list_get", |mut host: Host<'_>, whole: Ref, index: i64| {
        let item = at(&list_in(&host, whole)?.of, index);

        option(&mut host, item)
    })?;

    linker.func_wrap(MODULE, "list_first", |mut host: Host<'_>, whole: Ref| {
        let item = list_in(&host, whole)?.of.get(0);

        option(&mut host, item)
    })?;

    linker.func_wrap(MODULE, "list_last", |mut host: Host<'_>, whole: Ref| {
        let whole = list_in(&host, whole)?;
        let item = whole.of.length.checked_sub(1).and_then(|last| whole.of.get(last));

        option(&mut host, item)
    })?;

    linker.func_wrap(MODULE, "list_contains", |mut host: Host<'_>, whole: Ref, item: Ref| {
        let (whole, wanted) = (list_in(&host, whole)?, take(&host, item)?);

        for item in whole.of.each() {
            if equal(&mut host, &item, &wanted)? {
                return Ok(1);
            }
        }

        Ok(0)
    })?;

    linker.func_wrap(MODULE, "list_concat", |mut host: Host<'_>, first: Ref, second: Ref| {
        let (first, second) = (list_in(&host, first)?, list_in(&host, second)?);
        let count = first.of.length + second.of.length;

        spend(&mut host, count)?;
        reserve(&mut host, count * size_of::<Value>())?;

        let both = [first.of.items(), second.of.items()].concat();
        let both = list(&mut host, both)?;

        hold(&mut host, both)
    })?;

    linker.func_wrap(MODULE, "list_reverse", |mut host: Host<'_>, whole: Ref| {
        let whole = list_in(&host, whole)?;

        spend(&mut host, whole.of.length)?;
        reserve(&mut host, whole.of.length * size_of::<Value>())?;

        let reversed = whole.of.read(|items| items.iter().rev().cloned().collect());
        let reversed = list(&mut host, reversed)?;

        hold(&mut host, reversed)
    })?;

    linker.func_wrap(MODULE, "list_join", |mut host: Host<'_>, whole: Ref, mark: Ref| {
        let (whole, mark) = (list_in(&host, whole)?, text_in(&host, mark)?);

        // Each text is taken, measured, and copied, however short it is.
        spend(&mut host, 4 * whole.of.length)?;

        let parts = whole.of.read(|items| {
            let texts = items.iter().map(|item| match item {
                Value::Text(text) => Some(text.clone()),
                _ => None,
            });

            texts.collect::<Option<Vec<_>>>()
        });

        let parts = parts.ok_or_else(|| wrong("a list of texts was expected"))?;
        let marks = mark.of.len().saturating_mul(parts.len());
        let length = parts.iter().map(|part| part.of.len()).sum::<usize>().saturating_add(marks);

        make_room(&mut host, length)?;

        let parts: Vec<&str> = parts.iter().map(|part| &*part.of).collect();

        hold_text(&mut host, parts.join(&*mark.of))
    })?;

    Ok(())
}

/// A list with one more item, written behind the others when nobody did so before.
///
/// Whoever holds a shorter list holds the new item too, without knowing. So only an item that is
/// less deep than the list goes there. That keeps the depth of every list true, and no list can
/// get into itself, because whatever holds a list is deeper than it.
fn add(host: &mut Host<'_>, whole: &Arc<Node<List>>, item: Value) -> Outcome<Arc<Node<List>>> {
    let List { buffer, length } = &whole.of;
    let fits = item.depth() < whole.depth;

    spend(host, 1)?;

    // What has room, or gets it, is asked for before the lock, because looking for garbage may drop
    // other lists.
    let (is_last, count, capacity) = {
        let buffer = buffer.read().unwrap_or_else(PoisonError::into_inner);

        (fits && buffer.items.len() == *length, buffer.items.len(), buffer.items.capacity())
    };

    if is_last {
        let more = if count == capacity { capacity.max(4) } else { 0 };

        let room = reserve(host, more * size_of::<Value>())?;
        let mut buffer = buffer.write().unwrap_or_else(PoisonError::into_inner);

        // Another round of a parallel loop may have added one since.
        if buffer.items.len() == *length {
            drop(room);

            if more > 0 {
                buffer.items.reserve_exact(more);
                buffer.charge.grow(more * size_of::<Value>());
            }

            buffer.items.push(item);
            drop(buffer);

            let list = List { buffer: whole.of.buffer.clone(), length: length + 1 };

            return node(host, list, whole.depth);
        }
    }

    spend(host, *length)?;
    reserve(host, (length + 1) * size_of::<Value>())?;

    let mut items = Vec::with_capacity(length + 1);

    whole.of.read(|old| items.extend_from_slice(old));
    items.push(item);

    list_node(host, items)
}

fn maps(linker: &mut Linker<State>) -> Outcome<()> {
    // Keys and values in turn become a map, where the last one wins.
    linker.func_wrap(MODULE, "map", |mut host: Host<'_>, count: u32| {
        let parts = parts(&mut host, count)?;
        let depth = depth_over(&parts)?;
        let mut entries = Tree::default();

        for pair in parts.chunks_exact(2) {
            let Value::Text(key) = &pair[0] else {
                return Err(wrong("the key of a map is a text"));
            };

            entries = set(&mut host, &entries, key.clone(), pair[1].clone())?;
        }

        hold_map(&mut host, entries, depth)
    })?;

    linker.func_wrap(MODULE, "map_length", |host: Host<'_>, whole: Ref| {
        Ok(map_in(&host, whole)?.of.len() as i64)
    })?;

    linker.func_wrap(MODULE, "map_get", |mut host: Host<'_>, whole: Ref, key: Ref| {
        let (whole, key) = (map_in(&host, whole)?, text_in(&host, key)?);

        spend(&mut host, whole.of.steps_to(&key.of))?;
        option(&mut host, whole.of.get(&key.of).cloned())
    })?;

    linker.func_wrap(MODULE, "map_has", |mut host: Host<'_>, whole: Ref, key: Ref| {
        let (whole, key) = (map_in(&host, whole)?, text_in(&host, key)?);

        spend(&mut host, whole.of.steps_to(&key.of))?;

        Ok(u32::from(whole.of.get(&key.of).is_some()))
    })?;

    linker.func_wrap(
        MODULE,
        "map_set",
        |mut host: Host<'_>, whole: Ref, key: Ref, value: Ref| {
            let (whole, key) = (map_in(&host, whole)?, text_in(&host, key)?);
            let value = take(&host, value)?;
            let depth = whole.depth.max(depth_over([&value])?);
            let entries = set(&mut host, &whole.of, key, value)?;

            hold_map(&mut host, entries, depth)
        },
    )?;

    linker.func_wrap(MODULE, "map_remove", |mut host: Host<'_>, whole: Ref, key: Ref| {
        let (whole, key) = (map_in(&host, whole)?, text_in(&host, key)?);

        spend(&mut host, 2 * whole.of.steps_to(&key.of) + whole.of.steps_of_change())?;
        reserve(&mut host, whole.of.cost_of_change())?;

        let entries = whole.of.remove(&key.of, &host.data().shared.meter);

        hold_map(&mut host, entries, whole.depth)
    })?;

    linker.func_wrap(MODULE, "map_keys", |mut host: Host<'_>, whole: Ref| {
        let whole = map_in(&host, whole)?;

        spend(&mut host, whole.of.len())?;
        reserve(&mut host, whole.of.len() * size_of::<Value>())?;

        let keys = whole.of.entries().map(|(key, _)| Value::Text(key.clone())).collect();
        let keys = list(&mut host, keys)?;

        hold(&mut host, keys)
    })?;

    linker.func_wrap(MODULE, "map_values", |mut host: Host<'_>, whole: Ref| {
        let whole = map_in(&host, whole)?;

        spend(&mut host, whole.of.len())?;
        reserve(&mut host, whole.of.len() * size_of::<Value>())?;

        let values = whole.of.entries().map(|(_, value)| value.clone()).collect();
        let values = list(&mut host, values)?;

        hold(&mut host, values)
    })?;

    Ok(())
}

fn item(host: &Host<'_>, whole: Ref, index: i64) -> Outcome<Value> {
    at(&list_in(host, whole)?.of, index).ok_or_else(|| wrong("no such item"))
}

fn at(list: &List, index: i64) -> Option<Value> {
    usize::try_from(index).ok().and_then(|index| list.get(index))
}

fn list_in(host: &Host<'_>, held: Ref) -> Outcome<Arc<Node<List>>> {
    match take(host, held)? {
        Value::List(list) => Ok(list),
        _ => Err(wrong("a list was expected")),
    }
}

fn map_in(host: &Host<'_>, held: Ref) -> Outcome<Arc<Node<Tree>>> {
    match take(host, held)? {
        Value::Map(map) => Ok(map),
        _ => Err(wrong("a map was expected")),
    }
}

fn set(host: &mut Host<'_>, entries: &Tree, key: Text, value: Value) -> Outcome<Tree> {
    spend(host, entries.steps_to(&key.of) + entries.steps_of_change())?;
    reserve(host, entries.cost_of_change())?;

    Ok(entries.set(key, value, &host.data().shared.meter))
}

fn hold_map(host: &mut Host<'_>, entries: Tree, depth: u32) -> Outcome<Ref> {
    let map = map_node(host, entries, depth)?;

    hold(host, map)
}

fn map_node(host: &mut Host<'_>, entries: Tree, depth: u32) -> Outcome<Value> {
    let charge = reserve(host, size_of::<Node<Tree>>())?;

    Ok(Value::Map(Node::new(entries, depth, charge)))
}

/// A map of these entries.
pub(crate) fn map(host: &mut Host<'_>, entries: Vec<(Text, Value)>) -> Outcome<Value> {
    let depth = depth_over(entries.iter().map(|(_, value)| value))?;
    let mut tree = Tree::default();

    for (key, value) in entries {
        tree = set(host, &tree, key, value)?;
    }

    map_node(host, tree, depth)
}
