//! What a plugin refuses, and which part of the setup that is.
//!
//! A plugin does not know where a part stands in the source. It names the block and the field, and Keela finds the place.

use std::fmt::{self, Display, Formatter};

use serde::{Deserialize, Serialize};

use crate::setup::{Block, Place, Value};

/// A part of a setup that a plugin has no files for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    /// The kind and the name of the block, such as an `agent` with the name `reviewer`.
    pub kind: String,
    pub name: String,
    /// The field, when it is only one. One in an inner block has the name of that before it, as in `allow.run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// What is wrong with it, and what helps, for people.
    pub why: String,
}

impl Refusal {
    /// Where it stands in the source. That is the block when the field is missing, because then it stands nowhere.
    pub fn place_in(&self, blocks: &[Block]) -> Option<Place> {
        let block = blocks.iter().find_map(|block| find(block, &self.kind, &self.name))?;

        let field = self.field.as_ref().and_then(|name| {
            let (first, inner) =
                name.split_once('.').map_or((&**name, None), |(a, b)| (a, Some(b)));
            let outer = block.field(first)?;

            let within = match (&outer.value, inner) {
                (Value::Block(block), Some(inner)) => block.field(inner),
                _ => None,
            };

            Some(within.unwrap_or(outer).place)
        });

        Some(field.unwrap_or(block.place))
    }
}

fn find<'b>(block: &'b Block, kind: &str, name: &str) -> Option<&'b Block> {
    if block.kind == kind && block.name == name {
        return Some(block);
    }

    block
        .fields
        .iter()
        .flat_map(|field| block.listed(&field.name))
        .find_map(|inner| find(inner, kind, name))
}

/// Why a plugin makes nothing of a setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Nobody said of which block it is, so it is of the whole setup.
    Whole { field: Option<String>, why: String },
    /// Never empty.
    Parts(Vec<Refusal>),
}

impl Refused {
    /// Something wrong with one field. [`Refused::of`] adds the block.
    pub fn field(name: impl Into<String>, why: impl Into<String>) -> Self {
        Self::Whole { field: Some(name.into()), why: why.into() }
    }

    /// Says which block it is. What already belongs to a block, such as one inside of this one, stays there.
    #[must_use]
    pub fn of(self, block: &Block) -> Self {
        match self {
            Self::Whole { field, why } => Self::Parts(vec![Refusal {
                kind: block.kind.clone(),
                name: block.name.clone(),
                field,
                why,
            }]),

            parts @ Self::Parts(_) => parts,
        }
    }

    /// Goes on after a part that is refused, so that people hear of all of them at once.
    ///
    /// # Errors
    ///
    /// Has every part that was refused.
    pub fn each<T>(
        items: impl IntoIterator<Item = T>,
        mut write: impl FnMut(T) -> Result<(), Self>,
    ) -> Result<(), Self> {
        let mut found: Vec<Refusal> = Vec::new();

        for item in items {
            match write(item) {
                Ok(()) => {}

                // Several blocks can share one, and it is wrong only once.
                Err(Self::Parts(parts)) => {
                    for part in parts {
                        if !found.contains(&part) {
                            found.push(part);
                        }
                    }
                }

                Err(whole) => return Err(whole),
            }
        }

        if found.is_empty() { Ok(()) } else { Err(Self::Parts(found)) }
    }
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self::Whole { field: None, why }
    }
}

impl From<&str> for Refused {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

impl Display for Refused {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole { why, .. } => out.write_str(why),

            Self::Parts(parts) => {
                let whys: Vec<_> = parts.iter().map(|part| part.why.as_str()).collect();

                out.write_str(&whys.join(", and "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::setup::Field;
    use crate::values::{block, field, list};

    fn at(place: u32, field: Field) -> Field {
        Field { place: Place(place), ..field }
    }

    fn setup() -> Block {
        let deny = block("deny", "", vec![at(3, field("run", list(["rm".to_owned()])))]);

        let mut agent = block("agent", "a", vec![at(2, field("deny", Value::Block(deny)))]);

        agent.place = Place(1);

        block("setup", "all", vec![field("agents", Value::List(vec![Value::Block(agent)]))])
    }

    #[test]
    fn a_refusal_leads_to_the_closest_place_that_there_is() {
        let blocks = [setup()];

        for (name, wanted) in [
            (None, 1),
            (Some("deny"), 2),
            (Some("deny.run"), 3),
            (Some("deny.read"), 2),
            (Some("model"), 1),
            (Some("desk.color"), 1),
        ] {
            let part = Refusal {
                kind: "agent".to_owned(),
                name: "a".to_owned(),
                field: name.map(str::to_owned),
                why: "no".to_owned(),
            };

            assert_eq!(part.place_in(&blocks), Some(Place(wanted)), "{name:?}");
            assert_eq!(Refusal { name: "b".to_owned(), ..part }.place_in(&blocks), None);
        }
    }

    #[test]
    fn all_parts_are_there_once_and_belong_to_the_block_that_is_wrong() {
        let setup = setup();

        let agent = setup.listed("agents").next().unwrap();
        let wrong = || Refused::field("model", "it is wrong").of(agent);

        let refused =
            Refused::each([wrong(), wrong().of(&setup), Refused::from("no").of(&setup)], Err);

        let Err(Refused::Parts(parts)) = &refused else { panic!("{refused:?}") };

        let blocks: Vec<_> = parts.iter().map(|part| part.name.as_str()).collect();

        assert_eq!(blocks, ["a", "all"]);
        assert_eq!(refused.unwrap_err().to_string(), "it is wrong, and no");

        let whole = Refused::each([wrong(), Refused::from("x")], Err);

        assert_eq!(whole, Err(Refused::from("x")));
        assert_eq!(Refused::each([1, 2], |_| Ok(())), Ok(()));
    }
}
