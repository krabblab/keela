//! A map that never changes: adding or removing something gives a new one, which shares nearly all
//! of its parts with the one before.
//!
//! It is a search tree in the order of its keys. Each side of a part holds at most three times as
//! many entries as the other, so the way to any entry stays short.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::memory::{Charge, Meter};
use crate::value::{Text, Value};

/// How many times larger one side can be than the other.
const LEAN: usize = 3;

/// How many steps it counts as to make one part.
const PART_STEPS: usize = 12;

/// How much larger the inner part of a side can be before turning once is not enough.
const INNER: usize = 2;

type Side = Option<Arc<Part>>;

#[derive(Debug, Clone, Default)]
pub(crate) struct Tree(Side);

#[derive(Debug)]
struct Part {
    key: Text,
    value: Value,
    count: usize,
    left: Side,
    right: Side,
    _charge: Charge,
}

/// The entries of a tree in the order of their keys.
pub(crate) struct Entries<'t> {
    /// The parts whose key comes next, with the nearest one last.
    waiting: Vec<&'t Part>,
}

impl Tree {
    pub fn len(&self) -> usize {
        count(&self.0)
    }

    /// How many parts are on the longest way down, at most.
    fn way(&self) -> usize {
        3 * (self.len() + 1).ilog2() as usize + 4
    }

    /// The most bytes that one change takes. Turning makes a few parts more than the way has.
    pub fn cost_of_change(&self) -> usize {
        self.way() * size_of::<Part>()
    }

    /// The most steps that the parts of one change count as.
    pub fn steps_of_change(&self) -> usize {
        self.way() * PART_STEPS
    }

    /// The most steps that finding a key counts as, which is compared with each one on the way.
    pub fn steps_to(&self, key: &str) -> usize {
        self.way() * (1 + key.len() / 8)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        let mut part = self.0.as_ref();

        while let Some(here) = part {
            part = match key.cmp(&here.key.of) {
                Ordering::Less => here.left.as_ref(),
                Ordering::Greater => here.right.as_ref(),
                Ordering::Equal => return Some(&here.value),
            };
        }

        None
    }

    pub fn set(&self, key: Text, value: Value, meter: &Arc<Meter>) -> Self {
        Self(Some(set(&self.0, key, value, meter)))
    }

    pub fn remove(&self, key: &str, meter: &Arc<Meter>) -> Self {
        // Going the way without a change would copy it.
        if self.get(key).is_none() { self.clone() } else { Self(remove(&self.0, key, meter)) }
    }

    pub fn entries(&self) -> Entries<'_> {
        let mut entries = Entries { waiting: Vec::new() };

        entries.go_left(&self.0);

        entries
    }
}

impl<'t> Entries<'t> {
    fn go_left(&mut self, mut side: &'t Side) {
        while let Some(part) = side {
            self.waiting.push(part);
            side = &part.left;
        }
    }
}

impl<'t> Iterator for Entries<'t> {
    type Item = (&'t Text, &'t Value);

    fn next(&mut self) -> Option<Self::Item> {
        let part = self.waiting.pop()?;

        self.go_left(&part.right);

        Some((&part.key, &part.value))
    }
}

fn count(side: &Side) -> usize {
    side.as_ref().map_or(0, |part| part.count)
}

fn part(key: Text, value: Value, left: Side, right: Side, meter: &Arc<Meter>) -> Arc<Part> {
    let count = count(&left) + count(&right) + 1;
    let charge = Charge::new(meter, size_of::<Part>());

    Arc::new(Part { key, value, count, left, right, _charge: charge })
}

/// Like [`part`], for sides of which one gained or lost an entry.
fn balanced(key: Text, value: Value, left: Side, right: Side, meter: &Arc<Meter>) -> Arc<Part> {
    let (lefts, rights) = (count(&left), count(&right));

    if lefts + rights < 2 {
        return part(key, value, left, right, meter);
    }

    if let Some(side) = right.as_ref().filter(|_| rights > LEAN * lefts) {
        if let Some(inner) =
            side.left.as_ref().filter(|inner| inner.count >= INNER * count(&side.right))
        {
            let outer = (side.key.clone(), side.value.clone(), side.right.clone());
            let first = part(key, value, left, inner.left.clone(), meter);
            let second = part(outer.0, outer.1, inner.right.clone(), outer.2, meter);

            return part(inner.key.clone(), inner.value.clone(), Some(first), Some(second), meter);
        }

        let first = part(key, value, left, side.left.clone(), meter);

        return part(side.key.clone(), side.value.clone(), Some(first), side.right.clone(), meter);
    }

    if let Some(side) = left.as_ref().filter(|_| lefts > LEAN * rights) {
        if let Some(inner) =
            side.right.as_ref().filter(|inner| inner.count >= INNER * count(&side.left))
        {
            let outer = (side.key.clone(), side.value.clone(), side.left.clone());
            let first = part(outer.0, outer.1, outer.2, inner.left.clone(), meter);
            let second = part(key, value, inner.right.clone(), right, meter);

            return part(inner.key.clone(), inner.value.clone(), Some(first), Some(second), meter);
        }

        let second = part(key, value, side.right.clone(), right, meter);

        return part(side.key.clone(), side.value.clone(), side.left.clone(), Some(second), meter);
    }

    part(key, value, left, right, meter)
}

fn set(side: &Side, key: Text, value: Value, meter: &Arc<Meter>) -> Arc<Part> {
    let Some(here) = side else {
        return part(key, value, None, None, meter);
    };

    let (left, right) = (here.left.clone(), here.right.clone());

    match key.of.cmp(&here.key.of) {
        Ordering::Equal => part(key, value, left, right, meter),

        Ordering::Less => {
            let left = Some(set(&left, key, value, meter));

            balanced(here.key.clone(), here.value.clone(), left, right, meter)
        }

        Ordering::Greater => {
            let right = Some(set(&right, key, value, meter));

            balanced(here.key.clone(), here.value.clone(), left, right, meter)
        }
    }
}

fn remove(side: &Side, key: &str, meter: &Arc<Meter>) -> Side {
    let here = side.as_ref()?;
    let (left, right) = (here.left.clone(), here.right.clone());

    let (left, right) = match key.cmp(&here.key.of) {
        Ordering::Less => (remove(&left, key, meter), right),
        Ordering::Greater => (left, remove(&right, key, meter)),

        Ordering::Equal => {
            // The next entry takes this place.
            let Some(old) = &right else {
                return left;
            };

            let (next, right) = without_first(old, meter);

            return Some(balanced(next.key.clone(), next.value.clone(), left, right, meter));
        }
    };

    Some(balanced(here.key.clone(), here.value.clone(), left, right, meter))
}

/// Takes the first entry out, without comparing any keys.
fn without_first<'t>(part: &'t Arc<Part>, meter: &Arc<Meter>) -> (&'t Arc<Part>, Side) {
    let Some(left) = &part.left else {
        return (part, part.right.clone());
    };

    let (first, left) = without_first(left, meter);
    let (key, value) = (part.key.clone(), part.value.clone());

    (first, Some(balanced(key, value, left, part.right.clone(), meter)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::value::Node;

    fn is_balanced(side: &Side) -> bool {
        side.as_ref().is_none_or(|part| {
            let (left, right) = (count(&part.left), count(&part.right));

            let fits = left + right < 2 || left <= LEAN * right && right <= LEAN * left;

            fits && is_balanced(&part.left) && is_balanced(&part.right)
        })
    }

    #[test]
    fn it_holds_the_same_as_a_map_that_changes_and_frees_what_it_took() {
        let meter = Arc::new(Meter::new(usize::MAX));
        let mut tree = Tree::default();
        let mut wanted = BTreeMap::new();
        let mut number = 7_u64;

        for round in 0..4000 {
            // A simple row of numbers that never repeats soon, and is the same in every run.
            number = number.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);

            let name = format!("{}", (number >> 33) % 500);
            let before = meter.used();

            // First it grows, and then it shrinks.
            if (number >> 40) % 4000 > round {
                let key = Node::new(name.as_str().into(), 0, Charge::new(&meter, 0));
                let cost = tree.cost_of_change();

                tree = tree.set(key, Value::Int(round.cast_signed()), &meter);
                wanted.insert(name, round.cast_signed());

                assert!(meter.used() <= before + cost);
            } else {
                tree = tree.remove(&name, &meter);
                wanted.remove(&name);
            }

            assert!(is_balanced(&tree.0), "round {round}");
            assert_eq!(tree.len(), wanted.len());
        }

        for key in 0..500 {
            let key = key.to_string();
            let found = tree.get(&key).map(|value| crate::operations::int(value).unwrap());

            assert_eq!(found.as_ref(), wanted.get(&key));
        }

        let found = tree.entries().map(|(key, _)| key.of.to_string());

        assert!(found.eq(wanted.into_keys()));

        drop(tree);

        assert_eq!(meter.used(), 0);
    }
}
