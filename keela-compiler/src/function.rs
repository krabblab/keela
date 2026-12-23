//! Writes the instructions of one function, and remembers which part of the source each is for.

use keela_syntax::Span;
use wasm_encoder::{BlockType, Encode, Instruction, ValType};

/// The largest function. The engine would take more, and needs about a thousand bytes of memory for
/// each byte to compile it.
const MAX_BYTES: usize = 200_000;

/// How many variables a function can have at the same time. The engine takes 50,000.
const MAX_VARIABLES: usize = 49_000;

/// How much a function can ask of the engine to keep its values apart. It looks at all of them at each
/// branch and loop, and at the references at each call, so the work grows with their product.
const MAX_STRAIN: usize = 32_000_000;

/// What one value costs at each of them, in time and in memory, compared with one at a branch.
const CALL_STRAIN: usize = 4;
const LOOP_STRAIN: usize = 28;

/// A file and a place in it, or nothing for code that nobody wrote.
pub(crate) type Place = Option<(usize, Span)>;

/// Something that a branch can leave or begin again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label(u32);

#[derive(Debug)]
pub(crate) struct Function {
    code: Vec<u8>,
    parameters: u32,
    locals: Vec<ValType>,

    /// The locals that nobody needs any more, which the next variable of their type takes.
    free: Vec<(u32, ValType)>,

    /// How many references are in use now.
    references: usize,

    /// How many values are made and wait for the others that something takes together with them.
    waiting: usize,

    /// What the variables cost until now.
    strain: usize,

    depth: u32,

    /// Where in the code each place begins.
    pub marks: Vec<(usize, Place)>,
}

impl Function {
    pub fn new(parameters: usize) -> Self {
        Self {
            code: Vec::new(),
            parameters: parameters as u32,
            locals: Vec::new(),
            free: Vec::new(),
            references: 0,
            waiting: 0,
            strain: 0,
            depth: 0,
            marks: vec![(0, None)],
        }
    }

    pub fn emit(&mut self, instruction: &Instruction<'_>) {
        if matches!(instruction, Instruction::Call(_) | Instruction::CallIndirect { .. }) {
            self.strain += CALL_STRAIN * (self.references + self.waiting);
        }

        instruction.encode(&mut self.code);
    }

    /// Says where in the source the next instructions come from.
    pub fn at(&mut self, place: Place) {
        if self.marks.last().is_some_and(|(_, last)| *last == place) {
            return;
        }

        self.marks.push((self.code.len(), place));
    }

    pub fn local(&mut self, of: ValType) -> u32 {
        self.references += usize::from(of == ValType::EXTERNREF);

        if let Some(found) = self.free.iter().rposition(|(_, free)| *free == of) {
            return self.free.swap_remove(found).0;
        }

        self.locals.push(of);

        self.parameters + self.locals.len() as u32 - 1
    }

    /// Gives a local back.
    pub fn release(&mut self, local: u32) {
        // Parameters keep their values.
        if let Some(index) = local.checked_sub(self.parameters) {
            let of = self.locals[index as usize];

            self.references -= usize::from(of == ValType::EXTERNREF);
            self.free.push((local, of));
        }
    }

    /// Says that a value was made which waits for others.
    pub fn wait(&mut self) {
        self.waiting += 1;
    }

    /// Says that something takes so many of the values that waited.
    pub fn taken(&mut self, count: usize) {
        self.waiting -= count;
    }

    /// How many values the engine has to keep apart now.
    fn values(&self) -> usize {
        self.locals.len() - self.free.len() + self.waiting
    }

    pub fn get(&mut self, local: u32) {
        self.emit(&Instruction::LocalGet(local));
    }

    pub fn set(&mut self, local: u32) {
        self.emit(&Instruction::LocalSet(local));
    }

    /// Opens a block, which a branch to its label leaves with what it gives.
    pub fn block(&mut self, gives: Option<ValType>) -> Label {
        self.open(&Instruction::Block(block_type(gives)))
    }

    /// Opens a loop, which a branch to its label begins again.
    pub fn repeat(&mut self) -> Label {
        self.strain += LOOP_STRAIN * self.values();
        self.open(&Instruction::Loop(BlockType::Empty))
    }

    pub fn when(&mut self, gives: Option<ValType>) -> Label {
        self.open(&Instruction::If(block_type(gives)))
    }

    fn open(&mut self, instruction: &Instruction<'_>) -> Label {
        self.emit(instruction);
        self.strain += self.values();
        self.depth += 1;

        Label(self.depth)
    }

    pub fn close(&mut self) {
        self.depth -= 1;
        self.emit(&Instruction::End);
    }

    pub fn branch(&mut self, to: Label) {
        self.emit(&Instruction::Br(self.depth - to.0));
    }

    pub fn branch_if(&mut self, to: Label) {
        self.emit(&Instruction::BrIf(self.depth - to.0));
    }

    /// Whether the function is larger than one can be.
    pub fn is_full(&self) -> bool {
        self.code.len() > MAX_BYTES || self.locals.len() > MAX_VARIABLES || self.strain > MAX_STRAIN
    }

    /// The bytes of the code, without what stands before it.
    pub fn size(&self) -> usize {
        self.code.len()
    }

    pub fn strain(&self) -> usize {
        self.strain
    }

    pub fn first_place(&self) -> (usize, Span) {
        self.marks.iter().find_map(|(_, place)| *place).unwrap_or((0, Span::new(0, 0)))
    }

    /// Ends the function, which has no more instructions then.
    pub fn end(&mut self) {
        self.emit(&Instruction::End);
    }

    pub fn encode(&self) -> wasm_encoder::Function {
        let mut function = wasm_encoder::Function::new_with_locals_types(self.locals.clone());

        function.raw(self.code.iter().copied());

        function
    }
}

fn block_type(gives: Option<ValType>) -> BlockType {
    gives.map_or(BlockType::Empty, BlockType::Result)
}
