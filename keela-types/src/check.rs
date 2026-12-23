//! Checks a project: names, types, results, and whether every case is covered.
//!
//! Functions and records name their types, so each body is checked alone, from the outside in.
//! What an expression should be is passed down to it, and an error stands at the innermost place
//! that is wrong.

pub(crate) mod blocks;
mod bodies;
mod calls;
mod expressions;
mod failures;
mod items;
mod mentions;
mod messages;
mod operators;
mod outside;
mod patterns;
mod permissions;
mod records;

use std::collections::HashMap;
use std::rc::Rc;

use keela_syntax::tree::{self, Expression, File, ItemKind, Name};
use keela_syntax::{Code, Diagnostic, MAX_ERRORS, Span};

use crate::checked::Checked;
use crate::graph;
use crate::project::{Problem, Project};
use crate::types::{Id, Kind, Signature, Type};

pub use mentions::names_in;
pub use permissions::Permissions;

use bodies::{Frame, Local};
use outside::{Outside, Part};

/// How many types can be inside of each other. A long row of constants could otherwise build one
/// that no later step can walk.
const MAX_TYPE_DEPTH: usize = 64;

/// How many parameters a function can have.
const MAX_PARAMETERS: usize = 50;

/// Reports every mistake in a project, up to 100, in the order of its files.
///
/// Types are checked once every file can be read, because the errors of half a file mislead.
pub fn check(project: &Project) -> Vec<Problem> {
    checked(project).err().unwrap_or_default()
}

/// Checks a project, and gives what is known about it when it has no mistake.
///
/// # Errors
///
/// Gives every mistake, like [`check`].
pub fn checked(project: &Project) -> Result<Checked<'_>, Vec<Problem>> {
    if !project.problems.is_empty() {
        return Err(project.problems.clone());
    }

    let mut checker = Checker {
        project,
        file: 0,
        names: vec![HashMap::new(); project.modules.len()],
        known: HashMap::new(),
        problems: Vec::new(),
        locals: HashMap::new(),
        opened: Vec::new(),
        frame: Frame::constant(),
        outside: 0,
        clock: 0,
        rewritten: Vec::new(),
        types: HashMap::new(),
        written: HashMap::new(),
        constants: Vec::new(),
        outside_uses: Outside::default(),
        permissions: HashMap::new(),
    };

    for &file in &project.order {
        checker.file = file;
        checker.outside_uses.open(file);
        checker.declare();
        checker.check_items();
    }

    checker.report_outside();

    let mut problems = checker.problems;

    if problems.is_empty() {
        return Ok(Checked {
            project,
            names: checker.names,
            known: checker.known,
            types: checker.types,
            written: checker.written,
            constants: checker.constants,
            permissions: checker.permissions.remove(&0).unwrap_or_default(),
        });
    }

    problems.sort_by_key(|problem| (problem.file, problem.diagnostic.span.start));

    Err(problems)
}

/// What a name at the top of a file stands for.
#[derive(Debug, Clone, Copy)]
pub enum Meaning {
    Item(Id),
    /// A file, after `use team.reviewer`.
    File(usize),
    /// An import that was reported.
    Unknown,
}

/// What is known about a declaration.
#[derive(Debug, Clone)]
pub(crate) enum Known {
    /// A constant or a named block, by the type of its value.
    Value(Type),
    Function(Rc<Signature>),
    Record(Rc<Record>),
    Enum(Rc<Enum>),
}

#[derive(Debug)]
pub(crate) struct Record {
    pub fields: Vec<Field>,
    pub by_name: HashMap<String, usize>,
    /// How many of them have no default.
    needed: usize,
    /// Whether two of them can be compared.
    comparable: bool,
    /// Whether an agent can answer with one.
    answerable: bool,
}

#[derive(Debug)]
pub(crate) struct Field {
    pub name: String,
    pub of: Type,
    has_default: bool,
}

#[derive(Debug)]
pub(crate) struct Enum {
    /// In the order of the source.
    pub values: Vec<String>,
    known: std::collections::HashSet<String>,
}

struct Checker<'p> {
    project: &'p Project,
    /// The file that is being checked.
    file: usize,
    /// What the names at the top of each file stand for, and where they got it.
    names: Vec<HashMap<&'p str, (Meaning, Span)>>,
    known: HashMap<Id, Known>,
    problems: Vec<Problem>,

    locals: HashMap<String, Local>,
    /// The names of all open scopes, and what each stood for before.
    opened: Vec<(String, Option<Local>)>,
    frame: Frame,
    /// How many small functions and parallel rounds are around. What is outside of the innermost
    /// one can be read there, and not changed.
    outside: usize,
    /// Counts what is read, to tell whether something was read since.
    clock: usize,
    /// The variables with a result that got a new one inside of the open loops, in that order.
    rewritten: Vec<String>,

    /// What each expression gives, by its place in memory. The project keeps the trees where they
    /// are for as long as this lives.
    types: HashMap<*const Expression, Type>,

    /// What each type in the source stands for, in the same way.
    written: HashMap<*const tree::Type, Type>,

    /// The constants and named blocks, each after the ones it needs.
    constants: Vec<Id>,

    outside_uses: Outside,

    /// What each file asks for in its `allow`.
    permissions: HashMap<usize, Permissions>,
}

impl<'p> Checker<'p> {
    fn tree(&self) -> &'p File {
        &self.project.modules[self.file].file
    }

    /// Whether nobody would see another error.
    fn is_full(&self) -> bool {
        self.problems.len() >= MAX_ERRORS
    }

    fn report(
        &mut self,
        code: Code,
        span: Span,
        message: impl Into<String>,
        help: impl Into<String>,
    ) {
        self.add(Diagnostic::new(code, span, message).with_help(help));
    }

    /// Reports something in a place that can hold a secret.
    fn report_private(
        &mut self,
        code: Code,
        span: Span,
        message: impl Into<String>,
        help: impl Into<String>,
    ) {
        self.add(Diagnostic::new(code, span, message).with_help(help).kept_private());
    }

    fn add(&mut self, diagnostic: Diagnostic) {
        let told = self.problems.iter().any(|problem| {
            problem.file == self.file && problem.diagnostic.span.start == diagnostic.span.start
        });

        if told || self.is_full() {
            return;
        }

        self.problems.push(Problem { file: self.file, diagnostic });
    }

    /// The name that was probably meant, as the end of a message.
    fn suggest<'a>(&self, wrong: &str, names: impl Iterator<Item = &'a str>) -> Option<String> {
        self.closest(wrong, names).map(|name| format!("Did you mean `{name}`?"))
    }

    /// The name that was probably meant.
    fn closest<'a>(&self, wrong: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
        // Nobody would see it.
        if self.is_full() {
            return None;
        }

        // Only a few are ever close, and a hostile file could hold very many.
        const LOOKED_AT: usize = 10_000;

        let allowed = if wrong.chars().count() < 5 { 1 } else { 2 };

        let is_type = |name: &str| name.starts_with(|c: char| c.is_ascii_uppercase());

        names
            .take(LOOKED_AT)
            .filter(|name| is_type(name) == is_type(wrong) && *name != wrong)
            .filter(|name| name.len().abs_diff(wrong.len()) <= allowed)
            .map(|name| (distance(wrong, name), name))
            .filter(|(distance, name)| *distance <= allowed && *distance < name.len())
            .min()
            .map(|(_, name)| name)
    }

    fn known(&self, id: Id) -> Option<&Known> {
        self.known.get(&id)
    }

    /// The line of a place in this file.
    fn line(&self, span: Span) -> usize {
        self.project.modules[self.file].source.line_of(span.start)
    }

    /// Checks what stands in the declarations, in an order in which every constant is known before
    /// it is used.
    fn check_items(&mut self) {
        let edges = self.mentions();
        let groups = graph::groups(&edges);

        for group in &groups {
            if graph::is_cycle(group, &edges) {
                self.report_circle(group, &edges);
            }
        }

        let count = self.tree().items.len();

        for node in groups.into_iter().flatten() {
            if node < count {
                self.outside_uses.enter(Part::Item(Id { file: self.file, item: node }));
                self.check_item(node);
            } else {
                self.outside_uses.enter(Part::Defaults);
                self.check_defaults(node - count);
            }
        }
    }

    /// Functions may call each other in a circle. A constant or a default in one has no value.
    fn report_circle(&mut self, group: &[usize], edges: &[Vec<usize>]) {
        let items = &self.tree().items;
        let is_default = |node: usize| node >= items.len();
        let is_const = |node: usize| {
            items
                .get(node)
                .is_some_and(|item| matches!(item.kind, ItemKind::Const(_) | ItemKind::Block(_)))
        };

        let item_of = |node: usize| if is_default(node) { node - items.len() } else { node };

        let name_of = |node: usize| item_name(&items[item_of(node)].kind);

        let begins = |node: &usize| is_const(*node) || is_default(*node);

        let Some(start) = group.iter().copied().find(begins) else {
            return;
        };

        let Some(name) = name_of(start) else {
            return;
        };

        let way = graph::way_around(start, group, edges);

        let mut others: Vec<_> = way
            .iter()
            .filter(|node| item_of(**node) != item_of(start))
            .filter_map(|node| name_of(*node))
            .map(|name| name.text.as_str())
            .collect();

        // A function and its defaults are one thing to a reader.
        others.dedup();

        let through = if others.is_empty() {
            String::new()
        } else {
            format!(", through {}", crate::project::all(others.into_iter()))
        };

        let what = if is_default(start) { "a default of " } else { "" };

        self.report(
            Code::ValueCircle,
            name.span,
            format!("{what}`{}` needs itself to get a value{through}", name.text),
            "Give one of them a value of its own",
        );

        for item in group.iter().filter(|node| is_const(**node)) {
            self.known.insert(Id { file: self.file, item: *item }, Known::Value(Type::Invalid));
        }
    }
}

fn item_name(kind: &ItemKind) -> Option<&Name> {
    match kind {
        ItemKind::Use(path) => path.last(),
        ItemKind::Const(binding) => Some(&binding.name),
        ItemKind::Function(function) => Some(&function.name),
        ItemKind::Record(record) => Some(&record.name),
        ItemKind::Enum(choices) => Some(&choices.name),

        ItemKind::Block(block) => match &block.label {
            Some(keela_syntax::tree::Label::Name(name)) => Some(name),
            Some(keela_syntax::tree::Label::Text(_)) | None => None,
        },
    }
}

/// How many letters have to be added, removed, replaced, or swapped with the next one to get from
/// one name to another.
fn distance(a: &str, b: &str) -> usize {
    const LONGEST: usize = 64;

    if a.len() > LONGEST || b.len() > LONGEST {
        return usize::MAX;
    }

    let (a, b) = (a.as_bytes(), b.as_bytes());

    // The rows of the last two letters are enough.
    let mut above: Vec<usize> = Vec::new();
    let mut row: Vec<usize> = (0..=b.len()).collect();

    for i in 1..=a.len() {
        let mut next = vec![i; b.len() + 1];

        for j in 1..=b.len() {
            let replaced = row[j - 1] + usize::from(a[i - 1] != b[j - 1]);

            next[j] = replaced.min(row[j] + 1).min(next[j - 1] + 1);

            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                next[j] = next[j].min(above[j - 2] + 1);
            }
        }

        above = std::mem::replace(&mut row, next);
    }

    row[b.len()]
}

fn kind_of(word: &str) -> Option<Kind> {
    Kind::ALL.into_iter().find(|kind| kind.word() == word)
}
