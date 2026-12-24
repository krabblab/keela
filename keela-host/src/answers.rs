//! What an answer with a type looks like: the schema that the agent gets, and the check of what it gave. An agent is
//! never believed, also when it promises to keep to the schema.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use serde_json::{Map, Value as Json, json};

use crate::collections::map;
use crate::decimal;
use crate::files::Attempt;
use crate::image::{AnswerNote, Image, Shape, Slot};
use crate::operations::{name_of, with_article};
use crate::state::{Host, list, record, reserve, text, wrap, wrong};
use crate::value::{Node, Value};

/// How many values can be inside of each other in an answer.
const DEEPEST: usize = 64;

/// How many values an answer can have. Every other answer that is small enough to be read has less, because only what it
/// leaves out takes no room in it.
const MOST_VALUES: usize = 2_000_000;

/// Many agents only take a schema of an object, so everything else is the only field of one.
const ONLY: &str = "answer";

/// How much memory it takes to look into an answer, for each byte of it.
const MEMORY_FOR_BYTE: usize = 8;

/// The type that an answer has to have.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'i> {
    pub image: &'i Image,
    pub note: &'i AnswerNote,
}

impl Wanted<'_> {
    /// The name of the type, as the source has it.
    pub fn name(&self) -> String {
        name_of(&self.note.of, self.image)
    }

    fn is_wrapped(&self) -> bool {
        !matches!(self.note.of, Shape::Record(_))
    }

    /// The JSON Schema of the answer, which is always one of an object.
    pub fn schema(&self) -> Json {
        let schemas = Schemas::new(self);

        let mut whole = match &self.note.of {
            Shape::Record(of) => schemas.record(*of),
            of => object(&[(ONLY, schemas.of(of))], &[ONLY]),
        };

        if !schemas.names.is_empty() {
            let named = schemas.names.iter().map(|(of, name)| (name.clone(), schemas.record(*of)));

            whole["$defs"] = Json::Object(named.collect());
        }

        whole
    }

    /// Reads an answer. The values are for the fields that it leaves out. The reason why it does not fit names the
    /// place, and nothing that the agent wrote.
    pub fn read(&self, host: &mut Host<'_>, answer: &str, defaults: &[Value]) -> Attempt<Value> {
        let _charge = reserve(host, MEMORY_FOR_BYTE * answer.len())?;

        let read = |host: &mut Host<'_>| {
            let whole: &RawValue = serde_json::from_str(answer)
                .map_err(|_| Unread::Wrong("it is not one JSON value".to_owned()))?;

            let mut reader = Reader { host, wanted: self, defaults, left: MOST_VALUES };

            if !self.is_wrapped() {
                return reader.value(&self.note.of, whole, &At::Whole, DEEPEST);
            }

            let entries = reader.entries(whole, "an object with the field `answer`", &At::Whole)?;

            match entries.as_slice() {
                [(name, value)] if name == ONLY => {
                    reader.value(&self.note.of, value, &At::Whole, DEEPEST)
                }

                _ => Err(Unread::Wrong(format!("it is no object with the field `{ONLY}` alone"))),
            }
        };

        match read(host) {
            Ok(value) => Ok(Ok(value)),
            Err(Unread::Wrong(why)) => Ok(Err(why)),
            Err(Unread::Stopped(stop)) => Err(stop),
        }
    }
}

/// Makes the schemas of the types in an answer.
struct Schemas<'w> {
    wanted: &'w Wanted<'w>,
    /// The records that are there more than once, or in themselves, each with a name of its own.
    names: BTreeMap<u32, String>,
}

impl<'w> Schemas<'w> {
    fn new(wanted: &'w Wanted<'w>) -> Self {
        let mut counts: HashMap<u32, usize> = HashMap::new();

        let slots = wanted.note.records.values().flatten().map(|slot| &slot.of);

        for of in slots.chain([&wanted.note.of]) {
            if let Some(record) = record_in(of) {
                *counts.entry(record).or_default() += 1;
            }
        }

        let mut names = BTreeMap::new();
        let mut taken = HashSet::new();

        for record in wanted.note.records.keys().filter(|record| counts[*record] > 1) {
            let name = name_of(&Shape::Record(*record), wanted.image);

            // Two files can have a record with the same name.
            let free = std::iter::once(name.clone())
                .chain((2..).map(|number| format!("{name}{number}")))
                .find(|name| taken.insert(name.clone()));

            names.extend(free.map(|name| (*record, name)));
        }

        Self { wanted, names }
    }

    fn of(&self, of: &Shape) -> Json {
        match of {
            Shape::Any => json!({}),
            Shape::Bool => json!({ "type": "boolean" }),
            // Without the smallest and the largest one, because the strict schemas of
            // <https://platform.claude.com/docs/en/build-with-claude/structured-outputs/schema-rules> refuse a limit.
            Shape::Int => json!({ "type": "integer" }),
            Shape::Decimal => json!({ "type": "number" }),
            Shape::Text => json!({ "type": "string" }),
            Shape::List(inner) => json!({ "type": "array", "items": self.of(inner) }),

            Shape::Map(inner) => {
                json!({ "type": "object", "additionalProperties": self.of(inner) })
            }

            Shape::Option(inner) => json!({ "anyOf": [self.of(inner), { "type": "null" }] }),

            Shape::Enum(of) => {
                let values = self.wanted.image.enums.get(*of as usize).map(|of| &of.parts);

                json!({ "type": "string", "enum": values })
            }

            Shape::Record(of) => match self.names.get(of) {
                Some(name) => json!({ "$ref": format!("#/$defs/{name}") }),
                None => self.record(*of),
            },
        }
    }

    fn record(&self, of: u32) -> Json {
        let (names, slots) = self.wanted.fields(of);
        let fields = || names.iter().map(String::as_str).zip(slots);

        let needed: Vec<_> =
            fields().filter(|(_, slot)| !can_be_left_out(slot)).map(|(name, _)| name).collect();

        let fields: Vec<_> = fields().map(|(name, slot)| (name, self.of(&slot.of))).collect();

        object(&fields, &needed)
    }
}

impl<'i> Wanted<'i> {
    /// The names of the fields of a record, and what they take.
    fn fields(&self, of: u32) -> (&'i [String], &'i [Slot]) {
        let names = self.image.records.get(of as usize).map_or(&[][..], |record| &record.parts);
        let slots = self.note.records.get(&of).map_or(&[][..], Vec::as_slice);

        (names, slots)
    }
}

fn object(fields: &[(&str, Json)], needed: &[&str]) -> Json {
    let fields: Map<_, _> =
        fields.iter().map(|(name, of)| ((*name).to_owned(), of.clone())).collect();

    json!({
        "type": "object",
        "properties": fields,
        "required": needed,
        "additionalProperties": false
    })
}

/// The record in a type, if there is one.
fn record_in(of: &Shape) -> Option<u32> {
    match of {
        Shape::Record(of) => Some(*of),
        Shape::List(inner) | Shape::Map(inner) | Shape::Option(inner) => record_in(inner),
        _ => None,
    }
}

fn can_be_left_out(slot: &Slot) -> bool {
    slot.default.is_some() || matches!(slot.of, Shape::Option(_))
}

/// Why an answer has no value.
enum Unread {
    Wrong(String),
    /// The program itself has to end, such as without memory.
    Stopped(wasmtime::Error),
}

impl From<wasmtime::Error> for Unread {
    fn from(stop: wasmtime::Error) -> Self {
        Self::Stopped(stop)
    }
}

/// Where a value is in an answer. A name that the agent made up is not shown.
enum At<'a> {
    Whole,
    Field(&'a Self, &'a str),
    Item(&'a Self, usize),
    Entry(&'a Self),
}

impl fmt::Display for At<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole => Ok(()),
            Self::Field(Self::Whole, name) => out.write_str(name),
            Self::Field(above, name) => write!(out, "{above}.{name}"),
            Self::Item(above, index) => write!(out, "{above}[{index}]"),
            Self::Entry(above) => write!(out, "{above}[...]"),
        }
    }
}

impl At<'_> {
    fn wrong(&self, what: &str) -> Unread {
        Unread::Wrong(match self {
            Self::Whole => format!("it {what}"),
            _ => format!("`{self}` {what}"),
        })
    }
}

struct Reader<'r, 'h, 'i> {
    host: &'r mut Host<'h>,
    wanted: &'r Wanted<'i>,
    defaults: &'r [Value],
    /// How many more values fit.
    left: usize,
}

type Read<T> = Result<T, Unread>;

impl Reader<'_, '_, '_> {
    /// Few letters can stand for many values, because a record also has the fields that are left out.
    fn takes(&mut self, values: usize) -> Read<()> {
        let left = self.left.checked_sub(values);

        self.left = left.ok_or_else(|| {
            let many = "has more than 2000000 values, with the fields that it leaves out";

            At::Whole.wrong(many)
        })?;

        Ok(())
    }

    fn value(&mut self, of: &Shape, raw: &RawValue, at: &At<'_>, deeper: usize) -> Read<Value> {
        let Some(deeper) = deeper.checked_sub(1) else {
            return Err(at.wrong(&format!("is inside of more than {DEEPEST} other values")));
        };

        // This one is looked at again, with a type.
        if !matches!(of, Shape::Any) {
            self.takes(1)?;
        }

        let (written, wanted) = (raw.get(), self.wanted);
        let expected = || with_article(&name_of(of, wanted.image));
        let other = || at.wrong(&format!("is {}, and {} was expected", kind(written), expected()));

        Ok(match of {
            Shape::Any => self.any(raw, at, deeper)?,

            Shape::Option(_) if written == "null" => Value::None,

            Shape::Option(inner) => {
                // In the answer, it is no value around another one.
                let value = self.value(inner, raw, at, deeper + 1)?;

                Value::Some(wrap(self.host, value)?)
            }

            Shape::Bool => match written {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => return Err(other()),
            },

            Shape::Int if is_number(written) => {
                let whole = number(written).filter(|number| number.fract().is_zero());

                Value::Int(
                    whole
                        .and_then(|number| number.to_i64())
                        .ok_or_else(|| at.wrong("is a number that no Int can be"))?,
                )
            }

            Shape::Decimal if is_number(written) => self.decimal(written, at)?,
            Shape::Text if written.starts_with('"') => self.text(raw, at)?,

            Shape::Enum(of) if written.starts_with('"') => {
                let value = plain(raw, at)?;
                let choices = wanted.image.enums.get(*of as usize).map(|of| &of.parts);
                let place = choices.and_then(|all| all.iter().position(|one| *one == value));

                match place {
                    Some(place) => Value::Choice { of: *of, value: place as u32 },

                    None => {
                        return Err(at.wrong(&format!(
                            "is no value of `{}`",
                            name_of(&Shape::Enum(*of), wanted.image)
                        )));
                    }
                }
            }

            Shape::List(inner) if written.starts_with('[') => {
                let mut items = Vec::new();

                for (index, item) in items_in(raw, at)?.into_iter().enumerate() {
                    items.push(self.value(inner, item, &At::Item(at, index), deeper)?);
                }

                list(self.host, items)?
            }

            Shape::Map(inner) if written.starts_with('{') => {
                let mut entries = Vec::new();

                for (key, value) in self.entries(raw, "a map", at)? {
                    let value = self.value(inner, value, &At::Entry(at), deeper)?;

                    entries.push((text(self.host, key)?, value));
                }

                map(self.host, entries)?
            }

            Shape::Record(of) if written.starts_with('{') => self.record(*of, raw, at, deeper)?,

            _ => return Err(other()),
        })
    }

    fn record(&mut self, of: u32, raw: &RawValue, at: &At<'_>, deeper: usize) -> Read<Value> {
        let (names, slots) = self.wanted.fields(of);

        self.takes(slots.len())?;

        let mut fields: Vec<Option<Value>> = vec![None; slots.len()];

        for (name, value) in self.entries(raw, "a record", at)? {
            let Some(index) = names.iter().position(|known| *known == name) else {
                let record = name_of(&Shape::Record(of), self.wanted.image);

                return Err(at.wrong(&format!("has a field that `{record}` does not have")));
            };

            let place = At::Field(at, &names[index]);

            fields[index] = Some(self.value(&slots[index].of, value, &place, deeper)?);
        }

        let mut given = Vec::with_capacity(fields.len());

        for (index, (field, slot)) in fields.into_iter().zip(slots).enumerate() {
            given.push(match (field, slot.default) {
                (Some(value), _) => value,

                (None, Some(default)) => self
                    .defaults
                    .get(default as usize)
                    .cloned()
                    .ok_or_else(|| wrong("a default is missing"))?,

                (None, None) if can_be_left_out(slot) => Value::None,
                (None, None) => return Err(At::Field(at, &names[index]).wrong("is missing")),
            });
        }

        Ok(record(self.host, of, given)?)
    }

    /// What nobody knows a type for keeps its own.
    fn any(&mut self, raw: &RawValue, at: &At<'_>, deeper: usize) -> Read<Value> {
        let written = raw.get();

        let of = match written.as_bytes().first() {
            Some(b'{') => Shape::Map(Box::new(Shape::Any)),
            Some(b'[') => Shape::List(Box::new(Shape::Any)),
            Some(b'"') => Shape::Text,
            Some(b't' | b'f') => Shape::Bool,
            Some(b'n') => return Ok(Value::None),
            _ if written.parse::<i64>().is_ok() => Shape::Int,
            _ => Shape::Decimal,
        };

        self.value(&of, raw, at, deeper + 1)
    }

    fn decimal(&mut self, written: &str, at: &At<'_>) -> Read<Value> {
        let value =
            number(written).ok_or_else(|| at.wrong("has more digits than a Decimal can have"))?;

        let charge = reserve(self.host, size_of::<Node<Decimal>>())?;

        Ok(Value::Decimal(Node::new(value, 0, charge)))
    }

    fn text(&mut self, raw: &RawValue, at: &At<'_>) -> Read<Value> {
        Ok(Value::Text(text(self.host, plain(raw, at)?)?))
    }

    /// The entries of an object. Nobody could say which one is meant when a name is there twice.
    fn entries<'t>(
        &self,
        raw: &'t RawValue,
        what: &str,
        at: &At<'_>,
    ) -> Read<Vec<(String, &'t RawValue)>> {
        if !raw.get().starts_with('{') {
            return Err(at.wrong(&format!("is {}, and {what} was expected", kind(raw.get()))));
        }

        // Everything else about it was read already.
        let Entries(entries) = serde_json::from_str(raw.get())
            .map_err(|_| at.wrong("has a name with a letter that does not exist"))?;

        let mut seen = HashSet::new();

        if entries.iter().any(|(name, _)| !seen.insert(name)) {
            return Err(at.wrong("has the same name twice"));
        }

        Ok(entries)
    }
}

fn plain(raw: &RawValue, at: &At<'_>) -> Read<String> {
    serde_json::from_str(raw.get())
        .map_err(|_| at.wrong("is a text with a letter that does not exist"))
}

fn items_in<'t>(raw: &'t RawValue, at: &At<'_>) -> Read<Vec<&'t RawValue>> {
    serde_json::from_str(raw.get()).map_err(|_| at.wrong("is a list that cannot be read"))
}

/// What a value of JSON is, for people.
fn kind(written: &str) -> &'static str {
    match written.as_bytes().first() {
        Some(b'{') => "an object",
        Some(b'[') => "a list",
        Some(b'"') => "a text",
        Some(b't' | b'f') => "true or false",
        Some(b'n') => "null",
        _ => "a number",
    }
}

fn is_number(written: &str) -> bool {
    written.starts_with(|first: char| first == '-' || first.is_ascii_digit())
}

/// The exact number, or nothing when it has too many digits. A float would round it without a word.
fn number(written: &str) -> Option<Decimal> {
    const MOST: i64 = 28;

    let (digits, power) = written.split_once(['e', 'E']).unwrap_or((written, "0"));
    let (sign, digits) = digits.strip_prefix('-').map_or(("", digits), |digits| ("-", digits));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));

    let all = format!("{whole}{part}");
    let short = all.trim_start_matches('0').trim_end_matches('0');

    if short.is_empty() {
        return Some(Decimal::ZERO);
    }

    let zeros = (all.len() - all.trim_end_matches('0').len()) as i64;
    let power: i64 = power.parse().ok()?;
    let power = power.checked_sub(part.len() as i64)?.checked_add(zeros)?;

    if !(-MOST..=MOST).contains(&power) || short.len() as i64 > MOST {
        return None;
    }

    if power >= 0 {
        return decimal::parse(&format!("{sign}{short}{}", "0".repeat(power as usize)));
    }

    let filled = format!("{short:0>width$}", width = power.unsigned_abs() as usize + 1);
    let (whole, part) = filled.split_at(filled.len() - power.unsigned_abs() as usize);

    decimal::parse(&format!("{sign}{whole}.{part}"))
}

/// The entries of an object in their order, also those with a name that is there twice.
struct Entries<'t>(Vec<(String, &'t RawValue)>);

impl<'t> Deserialize<'t> for Entries<'t> {
    fn deserialize<D: Deserializer<'t>>(deserializer: D) -> Result<Self, D::Error> {
        struct Look;

        impl<'t> Visitor<'t> for Look {
            type Value = Entries<'t>;

            fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.write_str("an object")
            }

            fn visit_map<A: MapAccess<'t>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = Vec::new();

                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }

                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(Look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex, OnceLock};

    use wasmtime::{Engine, Func, Linker, Module, Store};

    use crate::agents::Agents;
    use crate::image::Named;
    use crate::memory::Meter;
    use crate::permissions::Reach;
    use crate::program::config;
    use crate::state::{Shared, State};

    const MEMORY: usize = 200_000_000;

    /// Two records with the same name, as two files can have them, and one with many fields.
    fn image() -> Image {
        let named = |name: &str, parts: Vec<String>| Named { name: name.to_owned(), parts };
        let many = (0..200).map(|number| format!("field{number}")).collect();

        Image {
            records: vec![
                named("Node", vec!["next".to_owned()]),
                named("Node", vec!["one".to_owned(), "two".to_owned()]),
                named("Wide", many),
            ],
            ..Image::default()
        }
    }

    fn slot(of: Shape) -> Slot {
        Slot { of, default: None }
    }

    fn maybe(of: Shape) -> Shape {
        Shape::Option(Box::new(of))
    }

    fn list_of(of: Shape) -> Shape {
        Shape::List(Box::new(of))
    }

    /// The fields of the three records of the image.
    fn note(of: Shape) -> AnswerNote {
        let node = || slot(maybe(Shape::Record(0)));

        let records = [
            (0, vec![node()]),
            (1, vec![node(), slot(maybe(Shape::Record(1)))]),
            (2, vec![slot(maybe(Shape::Int)); 200]),
        ];

        AnswerNote { of, records: records.into() }
    }

    /// What an answer is, in a program without any code.
    fn read(of: Shape, answer: &str, memory: usize) -> Attempt<Value> {
        let engine = Engine::new(&config()).unwrap();
        let (image, meter) = (Arc::new(image()), Arc::new(Meter::new(memory)));

        let shared = Arc::new(Shared {
            literals: Vec::new(),
            constants: Vec::new(),
            image: image.clone(),
            meter,
            output: Mutex::new(Box::new(std::io::sink())),
            reach: Reach::new(&image.permissions),
            agents: Agents::default(),
            module: Module::new(&engine, b"\0asm\x01\0\0\0").unwrap(),
            linker: OnceLock::from(Linker::new(&engine)),
            counts: false,
            threads: Mutex::new(0),
            running: 0.into(),
            is_stopping: false.into(),
            asking: Mutex::default(),
            requests: Arc::default(),
            calls: 0.into(),
        });

        let mut store = Store::new(&engine, State::new(shared));

        let found = Arc::new(Mutex::new(None));
        let (keeps, answer) = (found.clone(), answer.to_owned());

        let reads = Func::wrap(&mut store, move |mut host: Host<'_>| {
            let note = note(of.clone());
            let value = Wanted { image: &image, note: &note }.read(&mut host, &answer, &[]);

            *keeps.lock().unwrap() = Some(value);
        });

        reads.typed::<(), ()>(&store).unwrap().call(&mut store, ()).unwrap();

        found.lock().unwrap().take().unwrap()
    }

    fn found(of: Shape, answer: &str) -> Result<Value, String> {
        read(of, answer, MEMORY).unwrap()
    }

    #[test]
    fn only_what_is_inside_of_another_value_in_the_answer_is_deeper() {
        let nodes = |count: usize| {
            format!("{}{{}}{}", r#"{"next":"#.repeat(count - 1), "}".repeat(count - 1))
        };

        assert!(found(Shape::Record(0), &nodes(64)).is_ok());

        assert!(
            found(Shape::Record(0), &nodes(65))
                .unwrap_err()
                .ends_with("is inside of more than 64 other values")
        );
    }

    #[test]
    fn a_short_answer_cannot_stand_for_too_many_values() {
        let records = |count: usize| format!(r#"{{"answer":[{}]}}"#, vec!["{}"; count].join(","));

        assert!(found(list_of(Shape::Record(2)), &records(9_000)).is_ok());

        assert_eq!(
            found(list_of(Shape::Record(2)), &records(10_000)).unwrap_err(),
            "it has more than 2000000 values, with the fields that it leaves out"
        );

        // As many as fit into an answer without that.
        let numbers = format!(r#"{{"answer":[{}]}}"#, vec!["1"; 499_990].join(","));

        assert!(found(list_of(maybe(Shape::Int)), &numbers).is_ok());
    }

    /// Reading takes memory of its own, which no value shows.
    #[test]
    fn an_answer_has_to_leave_room_for_reading_it() {
        let text = format!(r#"{{"answer":"{}"}}"#, "a".repeat(100_000));

        assert!(read(Shape::Text, &text, 1_000_000).is_ok());
        assert!(read(Shape::Text, &text, 500_000).is_err());
    }

    #[test]
    fn what_has_no_type_keeps_its_own() {
        let answer = r#"{"answer":[1,-9223372036854775808,99999999999999999999,1.0,"a",null,true,{"b":[]}]}"#;

        let Value::List(items) = found(Shape::Any, answer).unwrap() else {
            panic!("a list was expected");
        };

        let items = &items.of.buffer.read().unwrap().items;

        let [
            Value::Int(1),
            Value::Int(i64::MIN),
            Value::Decimal(large),
            Value::Decimal(_),
            Value::Text(_),
            Value::None,
            Value::Bool(true),
            Value::Map(_),
        ] = items.as_slice()
        else {
            panic!("{items:?}");
        };

        assert_eq!(large.of.to_string(), "99999999999999999999");

        assert_eq!(
            found(Shape::Any, r#"{"answer":123456789012345678901234567890}"#).unwrap_err(),
            "it has more digits than a Decimal can have"
        );
    }

    #[test]
    fn only_the_field_that_was_asked_for_has_the_answer() {
        for answer in ["{}", r#"{"other":1}"#, r#"{"answer":1,"other":1}"#] {
            assert_eq!(
                found(Shape::Int, answer).unwrap_err(),
                "it is no object with the field `answer` alone"
            );
        }

        assert_eq!(
            found(Shape::Record(0), r#"{"\ud800":1}"#).unwrap_err(),
            "it has a name with a letter that does not exist"
        );
    }

    #[test]
    fn two_records_with_one_name_have_two_schemas() {
        let mut note = note(Shape::Record(1));

        // Only a type that is in the answer is in a note.
        note.records.remove(&2);

        let schema = Wanted { image: &image(), note: &note }.schema();

        let to = |name: &str| json!({ "anyOf": [{ "$ref": format!("#/$defs/{name}") }, { "type": "null" }] });

        assert_eq!(schema["properties"], json!({ "one": to("Node"), "two": to("Node2") }));
        assert_eq!(schema["$defs"]["Node"]["properties"], json!({ "next": to("Node") }));
        assert_eq!(schema["$defs"]["Node2"]["properties"]["two"], to("Node2"));
    }

    #[test]
    fn a_number_is_exact_or_none() {
        for (written, wanted) in [
            ("0", "0"),
            ("-0.0", "0"),
            ("0e99999999999999999999", "0"),
            ("5.0", "5"),
            ("1e3", "1000"),
            ("-1.50E-2", "-0.015"),
            ("120e-1", "12"),
            ("0.1", "0.1"),
            ("1234567890123456789012345678", "1234567890123456789012345678"),
        ] {
            let found = number(written).map(|number| number.normalize().to_string());

            assert_eq!(found.as_deref(), Some(wanted), "{written}");
        }

        for written in ["12345678901234567890123456789", "1e29", "1e-29", "1e99999999999999999999"]
        {
            assert_eq!(number(written), None, "{written}");
        }
    }
}
