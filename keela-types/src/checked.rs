//! What is known about a project without mistakes, for whoever compiles it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use keela_syntax::tree::{self, Expression, File, Item};
use keela_syntax::{Source, Span};

use crate::Project;
use crate::check::{Asking, Known, Meaning, Permissions, Record};
use crate::types::{Id, Kind, Signature, Type};

/// A project without mistakes, with the types of everything in it.
///
/// Its questions are about parts of this project's own trees. What the checker never met, such as
/// the fields of a block, has the type `Invalid`.
#[derive(Debug)]
pub struct Checked<'p> {
    pub(crate) project: &'p Project,
    pub(crate) names: Vec<HashMap<&'p str, (Meaning, Span)>>,
    pub(crate) known: HashMap<Id, Known>,
    pub(crate) types: HashMap<*const Expression, Type>,
    pub(crate) written: HashMap<*const tree::Type, Type>,
    pub(crate) constants: Vec<Id>,
    pub(crate) permissions: Permissions,
    pub(crate) asking: Asking,
}

impl<'p> Checked<'p> {
    pub fn project(&self) -> &'p Project {
        self.project
    }

    pub fn file(&self, file: usize) -> &'p File {
        &self.project.modules[file].file
    }

    pub fn source(&self, file: usize) -> &'p Source {
        &self.project.modules[file].source
    }

    pub fn item(&self, id: Id) -> &'p Item {
        &self.file(id.file).items[id.item]
    }

    /// What a name at the top of a file stands for.
    pub fn meaning(&self, file: usize, name: &str) -> Option<Meaning> {
        self.names[file].get(name).map(|(meaning, _)| *meaning)
    }

    /// What an expression gives.
    pub fn type_of(&self, expression: &Expression) -> Type {
        self.types.get(&std::ptr::from_ref(expression)).cloned().unwrap_or(Type::Invalid)
    }

    /// What a type in the source stands for.
    pub fn written(&self, written: &tree::Type) -> Type {
        self.written.get(&std::ptr::from_ref(written)).cloned().unwrap_or(Type::Invalid)
    }

    /// The type of a constant or a block with a name.
    pub fn value(&self, id: Id) -> Type {
        match self.known.get(&id) {
            Some(Known::Value(of)) => of.clone(),
            _ => Type::Invalid,
        }
    }

    pub fn signature(&self, id: Id) -> Option<Rc<Signature>> {
        match self.known.get(&id) {
            Some(Known::Function(signature)) => Some(signature.clone()),
            _ => None,
        }
    }

    /// The names and types of a record's fields, in the order of the source.
    pub fn fields(&self, id: Id) -> impl ExactSizeIterator<Item = (&str, &Type)> {
        let fields = self.record(id).map_or(&[][..], |record| &record.fields);

        fields.iter().map(|field| (field.name.as_str(), &field.of))
    }

    /// Whether a field has a value when nobody gives one.
    pub fn has_default(&self, id: Id, field: usize) -> bool {
        self.record(id)
            .and_then(|record| record.fields.get(field))
            .is_some_and(|field| field.has_default)
    }

    /// The place of a field among those of its record.
    pub fn field(&self, id: Id, name: &str) -> Option<usize> {
        self.record(id)?.by_name.get(name).copied()
    }

    /// The values of an enum, in the order of the source.
    pub fn values(&self, id: Id) -> &[String] {
        match self.known.get(&id) {
            Some(Known::Enum(choices)) => &choices.values,
            _ => &[],
        }
    }

    /// Every constant and every block with a name, each after the ones it needs.
    pub fn constants(&self) -> &[Id] {
        &self.constants
    }

    /// What the program asks for: only its main file can say so.
    pub fn permissions(&self) -> &Permissions {
        &self.permissions
    }

    /// Where the program asks an agent, by the number of the file. A file without `main` never does.
    pub fn asks(&self) -> &[(usize, Span)] {
        &self.asking.asks
    }

    /// The constants and blocks that can hold an agent which the program asks, each with the place where it is
    /// used first. One that is only made while the program runs is not among them.
    pub fn askable(&self) -> impl Iterator<Item = (Id, (usize, Span))> {
        let mentioned = self.asking.mentioned.iter().copied();

        mentioned.filter(|(id, _)| self.value(*id).holds_agent())
    }

    /// Whether the program can come to an agent that is not among those of [`askable`](Self::askable): it makes one
    /// while it runs, or finds one inside of something else.
    pub fn has_other_agents(&self) -> bool {
        let mut mentioned = self.asking.mentioned.iter().map(|(id, _)| self.value(*id));

        self.asking.makes_agents
            || mentioned
                .any(|of| !of.holds_agent() && self.leads_to_agent(&of, &mut HashSet::new()))
    }

    /// Whether an agent can come out of a value, also from a function in it.
    fn leads_to_agent(&self, of: &Type, seen: &mut HashSet<Id>) -> bool {
        match of {
            Type::Block(kind) => *kind == Kind::Agent,

            // A record can have others of its own kind inside.
            Type::Record(id, _) => {
                seen.insert(*id) && self.fields(*id).any(|(_, of)| self.leads_to_agent(of, seen))
            }

            Type::Function(signature) => signature
                .parameters
                .iter()
                .chain([&signature.returns])
                .any(|of| self.leads_to_agent(of, seen)),

            _ => of.inside().is_some_and(|of| self.leads_to_agent(of, seen)),
        }
    }

    fn record(&self, id: Id) -> Option<&Record> {
        match self.known.get(&id) {
            Some(Known::Record(record)) => Some(record),
            _ => None,
        }
    }
}
