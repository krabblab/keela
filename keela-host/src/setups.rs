//! Agents and everything else that a setup is made of, and what is left of them for those who
//! install them.

use keela_target as target;
use rust_decimal::Decimal;
use wasmtime::Linker;

use crate::amounts::Measure;
use crate::image::{BlockNote, FieldNote, Image};
use crate::operations::MODULE;

use crate::state::{
    Host, Outcome, Ref, State, depth_over, hold, parts, reserve, spend, take, text, text_in, wrong,
};

use crate::stop::{Stop, Why};
use crate::value::{Block, FieldAt, Node, Part, Text, Value};

/// How many values a setup can have. Parts that are shared count each time, because they are copied
/// for whoever installs them.
const MOST_VALUES: usize = 100_000;

/// How many bytes its texts can have, counted in the same way.
const MOST_BYTES: usize = 16_000_000;

/// How many blocks and lists can be inside of each other.
const DEEPEST: usize = 100;

/// A field that has a value.
type Given = (FieldAt, Value);

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(
        MODULE,
        "block",
        |mut host: Host<'_>, kind: Ref, name: Ref, made: u32, count: u32| {
            let fields = fields(&mut host, made, count)?;
            let (kind, name) = (text_in(&host, kind)?, text_in(&host, name)?);

            let block = block(&mut host, Block { kind, name, fields, made })?;

            hold(&mut host, block)
        },
    )?;

    // A copy with other values for some fields.
    linker.func_wrap(
        MODULE,
        "with_block",
        |mut host: Host<'_>, whole: Ref, changes_note: u32, count: u32| {
            let changes = fields(&mut host, changes_note, count)?;

            let Value::Block(whole) = take(&host, whole)? else {
                return Err(wrong("a block was expected"));
            };

            let image = host.data().shared.image.clone();
            let mut name = whole.of.name.clone();
            let mut fields = Vec::new();

            for (at, value) in changes {
                match value {
                    Value::Text(text) if note(&image, at)?.name == "name" => name = text,
                    value => fields.push((at, value)),
                }
            }

            let fields = with(&mut host, &whole.of.fields, fields)?;
            let kind = whole.of.kind.clone();
            let changed = block(&mut host, Block { kind, name, fields, made: changes_note })?;

            hold(&mut host, changed)
        },
    )?;

    Ok(())
}

/// Takes the values of a block that were put aside, each with its place in the image.
fn fields(host: &mut Host<'_>, block: u32, count: u32) -> Outcome<Vec<Given>> {
    let values = parts(host, count)?;
    let places = (0..count).map(|field| FieldAt { block, field });
    let given: Vec<_> = places.zip(values).collect();

    for (at, value) in &given {
        is_more_than_nothing(host, *at, value)?;
    }

    Ok(given)
}

/// Every amount in a block is a limit. An agent could take one of zero or below for none at all, so no block has one.
fn is_more_than_nothing(host: &Host<'_>, at: FieldAt, value: &Value) -> Outcome<()> {
    let Value::Amount(amount) = value else {
        return Ok(());
    };

    if amount.of.value > Decimal::ZERO {
        return Ok(());
    }

    let field = note(&host.data().shared.image, at)?.name.clone();

    Err(Stop::because(Why::NotMoreThanNothing { field, amount: amount.of.to_string() }))
}

fn block(host: &mut Host<'_>, block: Block) -> Outcome<Value> {
    spend(host, block.fields.len())?;

    let depth = depth_over(block.fields.iter().map(|(_, value)| value))?;
    let bytes = size_of::<Node<Block>>() + block.fields.len() * size_of::<Given>();
    let charge = reserve(host, bytes)?;

    Ok(Value::Block(Node::new(block, depth, charge)))
}

/// Changes fields of a block. A block inside of it keeps what the change says nothing about.
fn with(host: &mut Host<'_>, fields: &[Given], changes: Vec<Given>) -> Outcome<Vec<Given>> {
    let image = host.data().shared.image.clone();
    let mut fields = fields.to_vec();

    for (at, value) in changes {
        let name = &note(&image, at)?.name;
        let mut place = None;

        for (index, (other, _)) in fields.iter().enumerate() {
            if note(&image, *other)?.name == *name {
                place = Some(index);
            }
        }

        let Some(place) = place else {
            fields.push((at, value));
            continue;
        };

        let value = match (&fields[place].1, value) {
            (Value::Block(old), Value::Block(new)) => {
                let fields = with(host, &old.of.fields, new.of.fields.clone())?;
                let (kind, name) = (new.of.kind.clone(), new.of.name.clone());

                block(host, Block { kind, name, fields, made: new.of.made })?
            }

            (_, value) => value,
        };

        fields[place] = (at, value);
    }

    Ok(fields)
}

fn note(image: &Image, at: FieldAt) -> Outcome<&FieldNote> {
    let block = image.blocks.get(at.block as usize);

    block
        .and_then(|block| block.fields.get(at.field as usize))
        .ok_or_else(|| wrong("no such field"))
}

/// Joins the pieces of a text, of which at least one is a secret.
pub(crate) fn join(host: &mut Host<'_>, pieces: &[Value]) -> Outcome<Value> {
    let mut joined: Vec<Part> = Vec::new();
    let mut plain = String::new();

    for piece in pieces {
        if let Value::Secret(parts) = piece {
            for part in &parts.of {
                match part {
                    Part::Text(text) => plain.push_str(&text.of),

                    Part::Secret(name) => {
                        end_text(host, &mut plain, &mut joined)?;
                        joined.push(Part::Secret(name.clone()));
                    }
                }
            }
        } else if !piece.show(&host.data().shared.image, &mut plain) {
            return Err(wrong("this cannot be shown"));
        }
    }

    end_text(host, &mut plain, &mut joined)?;

    let bytes = size_of::<Node<Vec<Part>>>() + joined.len() * size_of::<Part>();
    let charge = reserve(host, bytes)?;

    Ok(Value::Secret(Node::new(joined, 0, charge)))
}

fn end_text(host: &mut Host<'_>, plain: &mut String, joined: &mut Vec<Part>) -> Outcome<()> {
    if !plain.is_empty() {
        joined.push(Part::Text(text(host, std::mem::take(plain))?));
    }

    Ok(())
}

/// Says what the values of a setup are, apart from the program. All of them share one limit.
pub(crate) struct Teller<'i> {
    image: &'i Image,
    values: usize,
    bytes: usize,
}

impl<'i> Teller<'i> {
    pub(crate) fn new(image: &'i Image) -> Self {
        Self { image, values: MOST_VALUES, bytes: MOST_BYTES }
    }

    /// There is no answer when the setup is too large.
    pub(crate) fn told(&mut self, value: &Value) -> Option<target::Value> {
        self.tell(value, DEEPEST)
    }

    fn tell(&mut self, value: &Value, deeper: usize) -> Option<target::Value> {
        use target::Value as Told;

        let deeper = deeper.checked_sub(1)?;

        self.values = self.values.checked_sub(1)?;

        Some(match value {
            Value::Bool(value) => Told::Bool(*value),
            Value::Int(value) => Told::Int(*value),
            Value::Decimal(value) => Told::Decimal(value.of.normalize().to_string()),
            Value::Text(text) => Told::Text(self.text(text)?),
            Value::Block(block) => Told::Block(self.block(&block.of, deeper)?),

            Value::Amount(amount) => {
                let digits = amount.of.value.normalize().to_string();

                match amount.of.of {
                    Measure::Duration => Told::Duration(digits),
                    Measure::Tokens => Told::Tokens(digits),
                    Measure::Usd => Told::Usd(digits),
                    Measure::Eur => Told::Eur(digits),
                    Measure::Gbp => Told::Gbp(digits),
                }
            }

            Value::Secret(parts) => {
                let parts = parts.of.iter().map(|part| {
                    Some(match part {
                        Part::Text(text) => target::Part::Text(self.text(text)?),
                        Part::Secret(name) => target::Part::Secret(self.text(name)?),
                    })
                });

                Told::Secret(parts.collect::<Option<_>>()?)
            }

            Value::List(list) => {
                let items = list.of.each().map(|item| self.tell(&item, deeper));

                Told::List(items.collect::<Option<_>>()?)
            }

            Value::Map(map) => {
                let entries = map
                    .of
                    .entries()
                    .map(|(key, value)| Some((self.text(key)?, self.tell(value, deeper)?)));

                Told::Map(entries.collect::<Option<_>>()?)
            }

            _ => return None,
        })
    }

    fn text(&mut self, text: &Text) -> Option<String> {
        self.bytes = self.bytes.checked_sub(text.of.len())?;

        Some(text.of.to_string())
    }

    fn block(&mut self, block: &Block, deeper: usize) -> Option<target::Block> {
        let made: Option<&BlockNote> = self.image.blocks.get(block.made as usize);
        let place = target::Place(made?.place);
        let (kind, name) = (self.text(&block.kind)?, self.text(&block.name)?);

        let fields = block.fields.iter().map(|(at, value)| {
            let note = note(self.image, *at).ok()?;

            Some(target::Field {
                name: note.name.clone(),
                value: self.tell(value, deeper)?,
                is_optional: note.is_optional,
                place: target::Place(note.place),
            })
        });

        let fields = fields.collect::<Option<_>>()?;

        Some(target::Block { kind, name, fields, place })
    }
}
