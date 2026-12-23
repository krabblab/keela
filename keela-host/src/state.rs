//! What a running program keeps, and how its values get there.

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

use wasmtime::{AsContext, AsContextMut, Caller, ExternRef, Linker, Module, Rooted, Trap};

use crate::image::Image;
use crate::memory::{Charge, Meter};
use crate::stop::{Stop, Why};
use crate::value::{Block, Buffer, Failure, List, MAX_DEPTH, Node, Record, Text, Value};

/// A value as WebAssembly sees it, which it can only hold and hand back.
pub(crate) type Ref = Option<Rooted<ExternRef>>;

pub(crate) type Host<'a> = Caller<'a, State>;

pub(crate) type Outcome<T> = wasmtime::Result<T>;

/// What each value costs that WebAssembly holds: the reference, and the box behind it.
const HELD: usize = 64;

/// How many steps it counts as to make such a value. It takes about as long as so many instructions.
const HELD_STEPS: usize = 60;

/// How much garbage may gather before anybody looks for it.
const FIRST_COLLECTION: usize = 16 * 1024 * 1024;

pub(crate) struct State {
    pub shared: Arc<Shared>,
    /// How much memory may be used before the next look for garbage.
    pub collect_at: usize,
    /// Values on their way into a list, a text, or a record, with the first one on top. They get
    /// there without a reference for each, which costs more than most operations.
    pub parts: Vec<Value>,
}

/// What all rounds of a parallel loop use together.
pub(crate) struct Shared {
    pub image: Arc<Image>,
    pub literals: Vec<Value>,
    pub constants: Vec<OnceLock<Value>>,
    pub meter: Arc<Meter>,
    pub output: Mutex<Box<dyn Write + Send>>,
    pub module: Module,
    pub linker: OnceLock<Linker<State>>,

    /// Whether every step counts. Then nothing runs at the same time, and the count is exact.
    pub counts: bool,

    /// How many more threads may start.
    pub threads: Mutex<usize>,
}

/// A value that WebAssembly holds.
struct Held {
    value: Value,
    _charge: Charge,
}

impl State {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self { collect_at: FIRST_COLLECTION, parts: Vec::new(), shared }
    }
}

/// Makes sure that so much memory is left, and takes it.
pub(crate) fn reserve(host: &mut impl AsContextMut<Data = State>, bytes: usize) -> Outcome<Charge> {
    let mut host = host.as_context_mut();
    let meter = host.data().shared.meter.clone();

    if !meter.has_room(bytes) || meter.used() + bytes > host.data().collect_at {
        host.gc(None)?;

        // Looking again only after the program has as much again keeps the cost in proportion.
        host.data_mut().collect_at = (meter.used() + bytes).saturating_mul(2).max(FIRST_COLLECTION);

        if !meter.has_room(bytes) {
            return Err(Stop::because(Why::TooMuchMemory(meter.limit())));
        }
    }

    Ok(Charge::new(&meter, bytes))
}

/// Counts work that WebAssembly does not see, about as much as if it did it itself.
pub(crate) fn spend(host: &mut impl AsContextMut<Data = State>, steps: usize) -> Outcome<()> {
    let mut host = host.as_context_mut();

    if !host.data().shared.counts {
        return Ok(());
    }

    let left = host.get_fuel()?.checked_sub(steps as u64).ok_or(Trap::OutOfFuel)?;

    host.set_fuel(left)
}

/// How many steps are left for something that has to count them on its own.
pub(crate) fn steps_left(host: &Host<'_>) -> Outcome<u64> {
    if host.data().shared.counts { host.get_fuel() } else { Ok(u64::MAX) }
}

pub(crate) fn hold(host: &mut impl AsContextMut<Data = State>, value: Value) -> Outcome<Ref> {
    spend(host, HELD_STEPS)?;

    let charge = reserve(host, HELD)?;

    ExternRef::new(host, Held { value, _charge: charge }).map(Some)
}

pub(crate) fn take(host: &impl AsContext<Data = State>, held: Ref) -> Outcome<Value> {
    let held = held.ok_or_else(|| wrong("a value is missing"))?;
    let data = held.data(host)?.and_then(|data| data.downcast_ref::<Held>());

    data.map(|held| held.value.clone()).ok_or_else(|| wrong("a value came from elsewhere"))
}

/// An error that only a mistake in the compiler can cause.
pub(crate) fn wrong(what: &str) -> wasmtime::Error {
    Stop::because(Why::Internal(what.to_owned()))
}

pub(crate) fn text(host: &mut Host<'_>, text: impl Into<Box<str>>) -> Outcome<Text> {
    let text = text.into();

    spend(host, text.len() / 8)?;

    let charge = reserve(host, size_of::<Node<Box<str>>>() + text.len())?;

    Ok(Node::new(text, 0, charge))
}

pub(crate) fn text_in(host: &Host<'_>, held: Ref) -> Outcome<Text> {
    match take(host, held)? {
        Value::Text(text) => Ok(text),
        _ => Err(wrong("a text was expected")),
    }
}

/// How many values are inside of each other in something that holds these.
pub(crate) fn depth_over<'v>(values: impl IntoIterator<Item = &'v Value>) -> Outcome<u32> {
    let depth = 1 + values.into_iter().map(Value::depth).max().unwrap_or(0);

    if depth > MAX_DEPTH { Err(Stop::because(Why::TooDeep)) } else { Ok(depth) }
}

pub(crate) fn list(host: &mut Host<'_>, items: Vec<Value>) -> Outcome<Value> {
    list_node(host, items).map(Value::List)
}

pub(crate) fn list_node(host: &mut Host<'_>, items: Vec<Value>) -> Outcome<Arc<Node<List>>> {
    spend(host, items.len())?;

    let depth = depth_over(&items)?;
    let charge = reserve(host, items.capacity() * size_of::<Value>())?;
    let length = items.len();
    let buffer = Arc::new(Buffer { items, charge }.into());

    node(host, List { buffer, length }, depth)
}

/// A list that shows the first items of a buffer.
pub(crate) fn node(host: &mut Host<'_>, list: List, depth: u32) -> Outcome<Arc<Node<List>>> {
    let charge = reserve(host, size_of::<Node<List>>() + size_of::<Buffer>())?;

    Ok(Node::new(list, depth, charge))
}

/// A value inside of another one: `some(...)` or `ok(...)`.
pub(crate) fn wrap(host: &mut Host<'_>, value: Value) -> Outcome<Arc<Node<Value>>> {
    let depth = depth_over([&value])?;
    let charge = reserve(host, size_of::<Node<Value>>())?;

    Ok(Node::new(value, depth, charge))
}

pub(crate) fn option(host: &mut Host<'_>, value: Option<Value>) -> Outcome<Ref> {
    let value = match value {
        Some(value) => Value::Some(wrap(host, value)?),
        None => Value::None,
    };

    hold(host, value)
}

pub(crate) fn failed(host: &mut Host<'_>, message: Text, place: Text) -> Outcome<Value> {
    let charge = reserve(host, size_of::<Node<Failure>>())?;

    Ok(Value::Failed(Node::new(Failure { message, place }, 0, charge)))
}

pub(crate) fn record(host: &mut Host<'_>, of: u32, fields: Vec<Value>) -> Outcome<Value> {
    spend(host, fields.len())?;

    let depth = depth_over(&fields)?;
    let bytes = size_of::<Node<Record>>() + fields.len() * size_of::<Value>();
    let charge = reserve(host, bytes)?;

    Ok(Value::Record(Node::new(Record { of, fields }, depth, charge)))
}

pub(crate) fn block(host: &mut Host<'_>, kind: Text, name: Text) -> Outcome<Value> {
    let charge = reserve(host, size_of::<Node<Block>>())?;

    Ok(Value::Block(Node::new(Block { kind, name }, 0, charge)))
}

/// Takes the values that were put aside last, in the order of the source.
pub(crate) fn parts(host: &mut Host<'_>, count: u32) -> Outcome<Vec<Value>> {
    let parts = &mut host.data_mut().parts;
    let start =
        parts.len().checked_sub(count as usize).ok_or_else(|| wrong("a part is missing"))?;

    Ok(parts.drain(start..).rev().collect())
}
