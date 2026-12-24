//! What the variables of a program hold.
//!
//! Values never change, so they are shared and never copied, and none can hold itself. Counting
//! who holds each one therefore finds everything that nobody needs any more.
//!
//! Only the memory of a list can get more, and `add` in `collections` keeps the rule there.

use std::fmt::Write;
use std::sync::{Arc, PoisonError, RwLock};

use rust_decimal::Decimal;

use crate::amounts::Amount;
use crate::image::Image;
use crate::memory::Charge;
use crate::tree::Tree;

/// How many values can be inside of each other. Comparing and dropping them takes stack for each.
pub(crate) const MAX_DEPTH: u32 = 10_000;

/// How many steps it counts as to look at one value inside of another.
pub(crate) const LOOK_STEPS: u64 = 4;

#[derive(Debug, Clone)]
pub(crate) enum Value {
    /// What `ok` holds when a function only says that it worked.
    Nothing,
    Bool(bool),
    Int(i64),
    /// A value of an enum, by the places of both in the image.
    Choice {
        of: u32,
        value: u32,
    },
    /// The place of a function in the program's table.
    Function(u32),
    Decimal(Arc<Node<Decimal>>),
    Amount(Arc<Node<Amount>>),
    Text(Text),
    List(Arc<Node<List>>),
    Map(Arc<Node<Tree>>),
    None,
    Some(Arc<Node<Self>>),
    Ok(Arc<Node<Self>>),
    Failed(Arc<Node<Failure>>),
    /// What a failure holds, once it was taken out.
    Error(Arc<Node<Failure>>),
    Record(Arc<Node<Record>>),
    Block(Arc<Node<Block>>),
    Secret(Arc<Node<Vec<Part>>>),
}

pub(crate) type Text = Arc<Node<Box<str>>>;

/// Something in memory of its own.
#[derive(Debug)]
pub(crate) struct Node<T> {
    pub of: T,
    /// How many values are inside of each other here.
    pub depth: u32,
    _charge: Charge,
}

/// The first items of a buffer. Adding one to the end of a list writes behind them, so a list that
/// grows in a loop is not copied each time, and nobody who holds a shorter one sees the new item.
#[derive(Debug)]
pub(crate) struct List {
    pub buffer: Arc<RwLock<Buffer>>,
    pub length: usize,
}

#[derive(Debug)]
pub(crate) struct Buffer {
    pub items: Vec<Value>,
    pub charge: Charge,
}

#[derive(Debug)]
pub(crate) struct Failure {
    pub message: Text,
    /// Where it began, as `main.keela:3:5`.
    pub place: Text,
}

#[derive(Debug)]
pub(crate) struct Record {
    pub of: u32,
    pub fields: Vec<Value>,
}

/// An agent, a setup, a skill, a hook, an MCP server, or a block inside of one.
#[derive(Debug)]
pub(crate) struct Block {
    pub kind: Text,
    pub name: Text,
    /// The place of each field in the image, and its value.
    pub fields: Vec<(FieldAt, Value)>,
    /// Which block of the image it was made with.
    pub made: u32,
}

/// The place of a field: its block in the image, and its number there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldAt {
    pub block: u32,
    pub field: u32,
}

/// A piece of a text with secrets in it.
#[derive(Debug, Clone)]
pub(crate) enum Part {
    Text(Text),
    /// The name of a secret.
    Secret(Text),
}

impl<T> Node<T> {
    pub fn new(of: T, depth: u32, charge: Charge) -> Arc<Self> {
        Arc::new(Self { of, depth, _charge: charge })
    }
}

impl List {
    /// Reads the items. Nothing else may be locked meanwhile, so whoever looks into the items of
    /// items takes them one by one with [`each`](Self::each).
    pub fn read<T>(&self, look: impl FnOnce(&[Value]) -> T) -> T {
        let buffer = self.buffer.read().unwrap_or_else(PoisonError::into_inner);

        look(&buffer.items[..self.length])
    }

    pub fn items(&self) -> Vec<Value> {
        self.read(<[Value]>::to_vec)
    }

    pub fn each(&self) -> impl Iterator<Item = Value> {
        (0..self.length).map_while(|index| self.get(index))
    }

    pub fn get(&self, index: usize) -> Option<Value> {
        self.read(|items| items.get(index).cloned())
    }
}

impl Value {
    pub fn depth(&self) -> u32 {
        match self {
            Self::List(node) => node.depth,
            Self::Map(node) => node.depth,
            Self::Some(node) | Self::Ok(node) => node.depth,
            Self::Record(node) => node.depth,
            Self::Block(node) => node.depth,

            Self::Nothing
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Choice { .. }
            | Self::Function(_)
            | Self::Decimal(_)
            | Self::Amount(_)
            | Self::Text(_)
            | Self::None
            | Self::Failed(_)
            | Self::Error(_)
            | Self::Secret(_) => 0,
        }
    }

    /// Whether everything in two values of one type is the same.
    ///
    /// Two values that share their parts can take very much longer to compare than to make, so
    /// each step takes one from `steps`, and there is no answer when none is left.
    pub fn is_equal(&self, other: &Self, steps: &mut u64) -> Option<bool> {
        *steps = steps.checked_sub(LOOK_STEPS)?;

        Some(match (self, other) {
            (Self::Nothing, Self::Nothing) | (Self::None, Self::None) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Choice { value: a, .. }, Self::Choice { value: b, .. }) => a == b,
            (Self::Decimal(a), Self::Decimal(b)) => a.of == b.of,
            (Self::Amount(a), Self::Amount(b)) => a.of == b.of,

            (Self::Text(a), Self::Text(b)) => {
                *steps = steps.checked_sub(a.of.len() as u64 / 8)?;

                a.of == b.of
            }

            (Self::Some(a), Self::Some(b)) => Arc::ptr_eq(a, b) || a.of.is_equal(&b.of, steps)?,

            (Self::List(a), Self::List(b)) => {
                if a.of.length != b.of.length {
                    return Some(false);
                }

                if Arc::ptr_eq(&a.of.buffer, &b.of.buffer) {
                    return Some(true);
                }

                for (a, b) in a.of.each().zip(b.of.each()) {
                    if !a.is_equal(&b, steps)? {
                        return Some(false);
                    }
                }

                true
            }

            (Self::Record(a), Self::Record(b)) => {
                Arc::ptr_eq(a, b) || all_equal(&a.of.fields, &b.of.fields, steps)?
            }

            (Self::Map(a), Self::Map(b)) => {
                if Arc::ptr_eq(a, b) {
                    return Some(true);
                }

                if a.of.len() != b.of.len() {
                    return Some(false);
                }

                for ((key, value), (other_key, other)) in a.of.entries().zip(b.of.entries()) {
                    *steps = steps.checked_sub(key.of.len() as u64 / 8)?;

                    if key.of != other_key.of || !value.is_equal(other, steps)? {
                        return Some(false);
                    }
                }

                true
            }

            _ => false,
        })
    }

    /// Adds the value to a text, if it is one of those that can stand in one.
    pub fn show(&self, image: &Image, out: &mut String) -> bool {
        // Writing to a string cannot fail.
        match self {
            Self::Text(text) => out.push_str(&text.of),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Decimal(value) => out.push_str(&shown(value.of)),
            Self::Amount(amount) => out.push_str(&amount.of.to_string()),
            Self::Error(failure) => out.push_str(&failure.of.message.of),
            Self::Choice { of, value } => out.push_str(image.choice(*of, *value)),

            Self::Int(value) => {
                let _ = write!(out, "{value}");
            }

            _ => return false,
        }

        true
    }

    /// How long the value is in a text, at least.
    pub fn shown_length(&self) -> usize {
        match self {
            Self::Text(text) => text.of.len(),
            Self::Error(failure) => failure.of.message.of.len(),
            _ => 48,
        }
    }
}

fn all_equal(a: &[Value], b: &[Value], steps: &mut u64) -> Option<bool> {
    for (a, b) in a.iter().zip(b) {
        if !a.is_equal(b, steps)? {
            return Some(false);
        }
    }

    Some(a.len() == b.len())
}

/// A Decimal as one would write it in Keela, always with a dot.
fn shown(value: Decimal) -> String {
    if value.is_zero() {
        return "0.0".to_owned();
    }

    let mut text = value.normalize().to_string();

    if !text.contains('.') {
        text += ".0";
    }

    text
}
