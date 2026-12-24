//! What reaches outside of the program. A declaration cannot, so that working out a stranger's
//! setup is safe and always gives the same.

use std::collections::{HashMap, HashSet};

use keela_syntax::{Code, Span};

use super::{Checker, Meaning, item_name};
use crate::types::Id;

/// The part of a file that is being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Part {
    Item(Id),
    /// The defaults of a function or a record. A caller gets them like constants.
    Defaults(Id),
}

impl Default for Part {
    /// Every check says where it is before it begins.
    fn default() -> Self {
        Self::Item(Id { file: 0, item: 0 })
    }
}

/// What a program does with agents, as far as that shows before it runs.
#[derive(Debug, Default)]
pub(crate) struct Asking {
    /// Each `ask` that `main` can reach.
    pub asks: Vec<(usize, Span)>,
    /// What is mentioned on the way there, each once and with its first place. Any of it can hold an agent.
    pub mentioned: Vec<(Id, (usize, Span))>,
    /// Each type that one of them wants its answer to have.
    pub typed: Vec<(usize, Span)>,
    /// Whether anything on the way there makes an agent, or a changed copy of one.
    pub makes_agents: bool,
}

/// Which part uses what.
#[derive(Debug, Default)]
pub(super) struct Outside {
    file: usize,
    part: Part,
    /// Each use of something that reaches outside, by its name in the language.
    reached: Vec<(Place, &'static str)>,
    /// Each mention of a declaration.
    mentioned: Vec<(Place, Id)>,
    /// Each type that an answer has to have.
    typed: Vec<Place>,
    /// Each part that makes an agent.
    makes_agents: HashSet<Part>,
}

#[derive(Debug, Clone, Copy)]
struct Place {
    part: Part,
    file: usize,
    span: Span,
}

impl Outside {
    pub fn enter(&mut self, part: Part) {
        self.part = part;
    }

    pub fn open(&mut self, file: usize) {
        self.file = file;
    }

    pub fn reach(&mut self, name: &'static str, span: Span) {
        self.reached.push((self.place(span), name));
    }

    pub fn mention(&mut self, id: Id, span: Span) {
        self.mentioned.push((self.place(span), id));
    }

    pub fn type_answer(&mut self, span: Span) {
        self.typed.push(self.place(span));
    }

    pub fn make_agent(&mut self) {
        self.makes_agents.insert(self.part);
    }

    fn place(&self, span: Span) -> Place {
        Place { part: self.part, file: self.file, span }
    }
}

impl Checker<'_> {
    /// Reports every declaration that reaches outside, also through functions that it uses. A
    /// function that is only handed on counts, because something calls it later.
    ///
    /// Then it says what the program does with agents.
    pub(super) fn report_outside(&mut self) -> Asking {
        let Outside { reached, mentioned, typed, makes_agents, .. } =
            std::mem::take(&mut self.outside_uses);
        let mut users: HashMap<Id, Vec<Id>> = HashMap::new();

        for (place, id) in &mentioned {
            if let Part::Item(user) = place.part {
                users.entry(*id).or_default().push(user);
            }
        }

        let mut reaches = HashMap::new();
        let mut waiting = Vec::new();

        for (place, name) in &reached {
            match place.part {
                Part::Item(id) if self.is_function(id) => waiting.push((id, *name)),

                _ => self.report_at(
                    *place,
                    format!(
                        "`{name}` reaches outside, and this is worked out before anything runs"
                    ),
                ),
            }
        }

        while let Some((id, name)) = waiting.pop() {
            if self.is_function(id) && reaches.insert(id, name).is_none() {
                let users = users.get(&id).into_iter().flatten();

                waiting.extend(users.map(|user| (*user, name)));
            }
        }

        let asking = self.asking(&reached, &mentioned, &typed, &makes_agents);

        for (place, id) in mentioned {
            let inside = matches!(place.part, Part::Item(user) if self.is_function(user));

            if let (false, Some(name)) = (inside, reaches.get(&id)) {
                let kind = &self.project.modules[id.file].file.items[id.item].kind;
                let function = item_name(kind).map_or("", |name| name.text.as_str());

                self.report_at(
                    place,
                    format!(
                        "`{function}` uses `{name}`, and this is worked out before anything runs"
                    ),
                );
            }
        }

        asking
    }

    /// Goes from `main` to everything that it can call, and to the defaults of each record that is made on the way.
    fn asking(
        &self,
        reached: &[(Place, &str)],
        mentioned: &[(Place, Id)],
        typed: &[Place],
        makes_agents: &HashSet<Part>,
    ) -> Asking {
        let main = match self.names[0].get("main") {
            Some((Meaning::Item(id), _)) if id.file == 0 && self.is_function(*id) => *id,
            _ => return Asking::default(),
        };

        let mut uses: HashMap<Part, Vec<Id>> = HashMap::new();

        for (place, id) in mentioned {
            uses.entry(place.part).or_default().push(*id);
        }

        let mut on_the_way = HashSet::new();
        let mut waiting = vec![Part::Item(main), Part::Defaults(main)];

        while let Some(part) = waiting.pop() {
            if !on_the_way.insert(part) {
                continue;
            }

            // A constant has its value before anything runs, so nothing in it is called from here.
            for used in uses.get(&part).into_iter().flatten() {
                if self.is_function(*used) {
                    waiting.push(Part::Item(*used));
                }

                waiting.push(Part::Defaults(*used));
            }
        }

        let counts = |place: &Place| on_the_way.contains(&place.part);

        let mut seen = HashSet::new();

        let asks = reached
            .iter()
            .filter(|(place, name)| *name == "ask" && counts(place))
            .map(|(place, _)| (place.file, place.span));

        let mentioned = mentioned
            .iter()
            .filter(|(place, id)| counts(place) && !self.is_function(*id) && seen.insert(*id))
            .map(|(place, id)| (*id, (place.file, place.span)));

        Asking {
            asks: asks.collect(),
            mentioned: mentioned.collect(),
            typed: typed
                .iter()
                .filter(|place| counts(place))
                .map(|place| (place.file, place.span))
                .collect(),
            makes_agents: makes_agents.iter().any(|part| on_the_way.contains(part)),
        }
    }

    fn report_at(&mut self, place: Place, message: String) {
        self.file = place.file;

        self.report(
            Code::Outside,
            place.span,
            message,
            "Do this in `main`, or in a function that it calls",
        );
    }

    fn is_function(&self, id: Id) -> bool {
        use keela_syntax::tree::ItemKind;

        matches!(self.project.modules[id.file].file.items[id.item].kind, ItemKind::Function(_))
    }
}
