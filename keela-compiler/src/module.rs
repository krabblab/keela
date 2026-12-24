//! Puts the functions of a program together, together with what they refer to.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use keela_host::{AnswerNote, BlockNote, Image, Literal, Mark, Named, Permissions, Shape, Slot};
use keela_syntax::Span;
use keela_syntax::tree::{For, ItemKind};
use keela_types::{Checked, Id, Signature, Type};

use wasm_encoder::{
    CodeSection, ConstExpr, ElementSection, Elements, EntityType, ExportKind, ExportSection,
    FunctionSection, GlobalSection, GlobalType, ImportSection, Module, RefType, TableSection,
    TableType, TypeSection, ValType,
};

use crate::arithmetic;
use crate::function::{Function, Place};
use crate::operations::Operation;
use crate::places::Places;
use crate::representation::of_type;

/// How large all functions can be together. A small source can ask for very much code, such as with
/// many records that leave out many fields.
const MAX_PROGRAM_BYTES: usize = 64_000_000;

/// How large they can be when a stranger's setup is only checked. Compiling that much takes a few
/// seconds.
const MAX_CHECKED_BYTES: usize = 2_000_000;

/// How much all its functions can ask of the engine for their values then. This much takes about two
/// seconds and 600 MB.
const MAX_CHECKED_STRAIN: usize = 12_000_000;

/// A function of the program that comes out.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Unit {
    /// Gives every constant its value.
    Start,
    /// Runs the function with this name.
    Main(Id),
    /// A function of the source that gets so many of its values. The defaults give the others.
    Function(Id, usize),
    /// The default of a parameter or a field.
    Default(Id, usize),
    /// Gives the value of a constant or a named block.
    Constant(Id),
    Literal(u32),
    /// The body of the `parallel for` with this number.
    Round(usize),
    Arithmetic(arithmetic::Arithmetic),
}

/// A `parallel for` that waits to become a function.
#[derive(Clone)]
pub(crate) struct Round<'p> {
    pub file: usize,
    pub each: &'p For,
    pub item: Type,
    /// Whether somebody wants what the rounds give.
    pub gives: bool,
    /// What the rounds see of the function around them.
    pub around: Vec<(&'p str, Type)>,
}

/// What a compiled program consists of.
pub(crate) struct Output {
    pub wasm: Vec<u8>,
    pub image: Image,
    /// The place of each mark in the image, for errors that show the source.
    pub marks: Vec<Place>,
    /// The places that the program can name in a failure, by their text.
    pub named: HashMap<String, (usize, Span)>,
    /// The number of each constant in the image.
    pub constants: HashMap<Id, u32>,
    /// The places in setups that the image has numbers for.
    pub setup_places: Vec<(usize, Span)>,
}

/// A part of the source that is too large to compile.
#[derive(Debug)]
pub(crate) struct TooLarge(pub usize, pub Span);

pub(crate) struct Program<'p> {
    pub checked: &'p Checked<'p>,
    pub image: Image,

    units: HashMap<Unit, u32>,
    waiting: VecDeque<Unit>,
    pub rounds: Vec<Round<'p>>,

    literals: HashMap<Literal, u32>,
    records: HashMap<Id, u32>,
    enums: HashMap<Id, u32>,
    orders: HashMap<Vec<u32>, u32>,

    types: TypeSection,
    signatures: HashMap<(Vec<ValType>, Vec<ValType>), u32>,

    /// Every function that has a number as a value.
    table: Vec<u32>,
    in_table: HashMap<Id, u32>,

    /// The constants that got a number, each with the global that holds it.
    globals: Vec<ValType>,

    /// The constants that something needs, or all of them.
    constants: HashSet<Id>,

    numbers: HashMap<Id, u32>,
    setup_places: Vec<(usize, Span)>,

    choices: HashMap<Id, HashMap<&'p str, u32>>,
    places: Places<'p>,
    named: HashMap<String, (usize, Span)>,
}

impl<'p> Program<'p> {
    pub fn new(checked: &'p Checked<'p>) -> Self {
        let image = Image {
            files: (0..checked.project().files())
                .map(|file| checked.source(file).name().to_owned())
                .collect(),
            ..Image::default()
        };

        let mut program = Self {
            checked,
            image,
            units: HashMap::new(),
            waiting: VecDeque::new(),
            rounds: Vec::new(),
            literals: HashMap::new(),
            records: HashMap::new(),
            enums: HashMap::new(),
            orders: HashMap::new(),
            types: TypeSection::new(),
            signatures: HashMap::new(),
            table: Vec::new(),
            in_table: HashMap::new(),
            globals: Vec::new(),
            constants: HashSet::new(),
            numbers: HashMap::new(),
            setup_places: Vec::new(),
            choices: HashMap::new(),
            places: Places::new(checked),
            named: HashMap::new(),
        };

        for operation in Operation::ALL {
            let (takes, gives) = operation.signature();

            program.signature(takes, gives);
        }

        program
    }

    /// The number of a function, which is compiled later.
    pub fn unit(&mut self, unit: Unit) -> u32 {
        let next = (Operation::ALL.len() + self.units.len()) as u32;

        if let Some(index) = self.units.get(&unit) {
            return *index;
        }

        if let Unit::Constant(id) = unit {
            self.constants.insert(id);
        }

        self.units.insert(unit.clone(), next);
        self.waiting.push_back(unit);

        next
    }

    pub fn signature(&mut self, takes: &[ValType], gives: &[ValType]) -> u32 {
        let next = self.signatures.len() as u32;
        let key = (takes.to_vec(), gives.to_vec());

        *self.signatures.entry(key).or_insert_with(|| {
            self.types.ty().function(takes.iter().copied(), gives.iter().copied());
            next
        })
    }

    pub fn literal(&mut self, literal: Literal) -> u32 {
        let next = self.image.literals.len() as u32;

        *self.literals.entry(literal.clone()).or_insert_with(|| {
            self.image.literals.push(literal);
            next
        })
    }

    pub fn record(&mut self, id: Id) -> u32 {
        if let Some(index) = self.records.get(&id) {
            return *index;
        }

        let index = self.image.records.len() as u32;
        let parts = self.checked.fields(id).map(|(name, _)| name.to_owned()).collect();

        self.records.insert(id, index);
        self.image.records.push(Named { name: self.name_of(id), parts });

        index
    }

    pub fn choices(&mut self, id: Id) -> u32 {
        if let Some(index) = self.enums.get(&id) {
            return *index;
        }

        let index = self.image.enums.len() as u32;
        let parts = self.checked.values(id).to_vec();

        self.enums.insert(id, index);
        self.image.enums.push(Named { name: self.name_of(id), parts });

        index
    }

    /// The place of a value among those of its enum.
    pub fn choice(&mut self, id: Id, name: &str) -> u32 {
        let checked = self.checked;

        let choices = self.choices.entry(id).or_insert_with(|| {
            let values = checked.values(id).iter().enumerate();

            values.map(|(index, value)| (value.as_str(), index as u32)).collect()
        });

        choices.get(name).copied().unwrap_or_default()
    }

    pub fn order(&mut self, order: Vec<u32>) -> u32 {
        let next = self.image.orders.len() as u32;

        *self.orders.entry(order.clone()).or_insert_with(|| {
            self.image.orders.push(order);
            next
        })
    }

    pub fn block_note(&mut self, note: BlockNote) -> u32 {
        self.image.blocks.push(note);

        self.image.blocks.len() as u32 - 1
    }

    pub fn setup_place(&mut self, file: usize, span: Span) -> u32 {
        self.setup_places.push((file, span));

        self.setup_places.len() as u32 - 1
    }

    pub fn shape(&mut self, of: &Type) -> u32 {
        let shape = self.shape_of(of);

        self.image.shapes.push(shape);

        self.image.shapes.len() as u32 - 1
    }

    /// The type of an answer, and which defaults it needs, each by its record and the place of its field.
    pub fn answer(&mut self, of: &Type) -> (u32, Vec<(Id, usize)>) {
        let mut note = AnswerNote { of: self.shape_of(of), records: BTreeMap::new() };
        let mut defaults = Vec::new();
        let mut waiting = vec![of.clone()];

        while let Some(of) = waiting.pop() {
            let Type::Record(id, _) = of else {
                waiting.extend(of.inside().cloned());
                continue;
            };

            let record = self.record(id);

            if note.records.contains_key(&record) {
                continue;
            }

            let checked = self.checked;
            let fields: Vec<_> = checked.fields(id).map(|(_, of)| of.clone()).collect();
            let mut slots = Vec::with_capacity(fields.len());

            for (field, of) in fields.iter().enumerate() {
                let default = checked.has_default(id, field).then(|| {
                    defaults.push((id, field));
                    defaults.len() as u32 - 1
                });

                slots.push(Slot { of: self.shape_of(of), default });
            }

            note.records.insert(record, slots);
            waiting.extend(fields);
        }

        self.image.answers.push(note);

        (self.image.answers.len() as u32 - 1, defaults)
    }

    fn shape_of(&mut self, of: &Type) -> Shape {
        match of {
            Type::Bool => Shape::Bool,
            Type::Int => Shape::Int,
            Type::Decimal => Shape::Decimal,
            Type::Text => Shape::Text,
            Type::List(inner) => Shape::List(Box::new(self.shape_of(inner))),
            Type::Map(inner) => Shape::Map(Box::new(self.shape_of(inner))),
            Type::Option(inner) => Shape::Option(Box::new(self.shape_of(inner))),
            Type::Record(id, _) => Shape::Record(self.record(*id)),
            Type::Enum(id, _) => Shape::Enum(self.choices(*id)),
            _ => Shape::Any,
        }
    }

    /// The number of a function as a value. When it can leave out values, the numbers after it are
    /// for calls that give one more each.
    pub fn in_table(&mut self, id: Id, signature: &Signature) -> u32 {
        if let Some(index) = self.in_table.get(&id) {
            return *index;
        }

        let first = self.table.len() as u32;

        for given in signature.needed..=signature.parameters.len() {
            let unit = self.unit(Unit::Function(id, given));

            self.table.push(unit);
        }

        self.in_table.insert(id, first);

        first
    }

    pub fn round(&mut self, round: Round<'p>) -> u32 {
        self.rounds.push(round);

        let unit = self.unit(Unit::Round(self.rounds.len() - 1));

        self.table.push(unit);

        self.table.len() as u32 - 1
    }

    /// Makes room for a constant: a global for its value, one that says whether it is there, and
    /// its number in the image.
    pub fn constant(&mut self, id: Id, of: ValType) -> (u32, u32, u32) {
        let index = self.image.constants;

        self.numbers.insert(id, index);

        self.image.constants += 1;

        (self.global(of), self.global(ValType::I32), index)
    }

    pub fn global(&mut self, of: ValType) -> u32 {
        self.globals.push(of);

        self.globals.len() as u32 - 1
    }

    pub fn name_of(&self, id: Id) -> String {
        match &self.checked.item(id).kind {
            ItemKind::Const(binding) => binding.name.text.clone(),
            ItemKind::Function(function) => function.name.text.clone(),
            ItemKind::Record(record) => record.name.text.clone(),
            ItemKind::Enum(choices) => choices.name.text.clone(),

            ItemKind::Block(_) | ItemKind::Use(_) => String::new(),
        }
    }

    pub fn signature_of(&self, id: Id) -> Rc<Signature> {
        self.checked.signature(id).unwrap_or_else(|| {
            Rc::new(Signature { parameters: Vec::new(), needed: 0, returns: Type::Invalid })
        })
    }

    /// A place in the source as text, such as `main.keela:3:5`.
    pub fn place_text(&mut self, file: usize, span: Span) -> String {
        let (line, column) = self.places.find(file, span.start);
        let text = format!("{}:{line}:{column}", self.image.files[file]);

        self.named.insert(text.clone(), (file, span));

        text
    }

    /// The functions that give the constants, each after the ones it needs.
    pub fn known_constants(&self) -> Vec<u32> {
        let known = self.checked.constants().iter().filter(|id| self.constants.contains(id));

        known.map(|id| self.units[&Unit::Constant(*id)]).collect()
    }

    /// Compiles `main` and everything it needs, in an order that only the source decides. Without
    /// a `main`, it compiles every constant.
    pub fn finish(mut self, main: Option<Id>) -> Result<Output, TooLarge> {
        let mut exports = ExportSection::new();
        let (mut size, mut strain) = (0, 0);

        let (most, most_strain) = if main.is_some() {
            (MAX_PROGRAM_BYTES, usize::MAX)
        } else {
            (MAX_CHECKED_BYTES, MAX_CHECKED_STRAIN)
        };

        if let Some(main) = main {
            let asked = self.checked.permissions();

            // Working out constants reaches nothing outside, so what they get has none of these.
            self.image.permissions = Permissions {
                read: asked.read.clone(),
                write: asked.write.clone(),
                run: asked.run.clone(),
                connect: asked.connect.clone(),
                connect_unverified: asked.connect_unverified.clone(),
                ask: asked.ask.clone(),
                agents: Vec::new(),
            };

            exports.export("main", ExportKind::Func, self.unit(Unit::Main(main)));
        } else {
            for id in self.checked.constants() {
                self.unit(Unit::Constant(*id));
            }
        }

        let mut kinds = FunctionSection::new();
        let mut functions: Vec<Function> = Vec::new();

        loop {
            // The start calls every constant, so it has to wait until all of them are known.
            let Some(unit) = self.waiting.pop_front() else {
                if self.units.contains_key(&Unit::Start) {
                    break;
                }

                exports.export("start", ExportKind::Func, self.unit(Unit::Start));

                continue;
            };

            let (signature, function) = crate::units::compile(&mut self, &unit);
            let (file, span) = function.first_place();

            size += function.size();
            strain += function.strain();

            if function.is_full() || size > most || strain > most_strain {
                return Err(TooLarge(file, span));
            }

            kinds.function(signature);
            functions.push(function);
        }

        exports.export("functions", ExportKind::Table, 0);

        Ok(self.assemble(&kinds, &exports, functions))
    }

    fn assemble(
        mut self,
        kinds: &FunctionSection,
        exports: &ExportSection,
        functions: Vec<Function>,
    ) -> Output {
        let mut imports = ImportSection::new();

        for operation in Operation::ALL {
            let (takes, gives) = operation.signature();
            let signature = self.signature(takes, gives);

            imports.import("keela", operation.name(), EntityType::Function(signature));
        }

        let mut tables = TableSection::new();

        tables.table(TableType {
            element_type: RefType::FUNCREF,
            minimum: self.table.len() as u64,
            maximum: Some(self.table.len() as u64),
            table64: false,
            shared: false,
        });

        let mut globals = GlobalSection::new();

        for of in &self.globals {
            let kind = GlobalType { val_type: *of, mutable: true, shared: false };

            globals.global(kind, &of_type(*of));
        }

        let mut elements = ElementSection::new();

        elements.active(None, &ConstExpr::i32_const(0), Elements::Functions(self.table.into()));

        let mut code = CodeSection::new();
        let mut marks = Vec::new();

        for function in functions {
            // What stops at the entry of a function belongs to whoever called it.
            marks.push((code.byte_len(), None));
            code.function(&function.encode());

            let content = code.byte_len() - function.size();

            marks.extend(function.marks.into_iter().map(|(at, place)| (content + at, place)));
        }

        let mut module = Module::new();

        module
            .section(&self.types)
            .section(&imports)
            .section(kinds)
            .section(&tables)
            .section(&globals)
            .section(exports)
            .section(&elements)
            .section(&code);

        let bytes = code.byte_len();
        let wasm = module.finish();

        // The functions end the file, so counting from its end needs no other size.
        let before = wasm.len() - bytes;

        let mut places = Vec::new();

        for (at, place) in marks {
            let position = place.map(|(file, span)| {
                let (line, column) = self.places.find(file, span.start);

                (file as u32, line, column)
            });

            let (file, line, column) = position.unwrap_or_default();

            self.image.marks.push(Mark { offset: (before + at) as u32, file, line, column });
            places.push(place);
        }

        Output {
            wasm,
            image: self.image,
            marks: places,
            named: self.named,
            constants: self.numbers,
            setup_places: self.setup_places,
        }
    }
}
