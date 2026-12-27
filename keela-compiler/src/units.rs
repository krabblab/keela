//! Compiles each kind of function that a program has.

use keela_host::{BlockNote, FieldNote, Literal};
use keela_syntax::Span;
use keela_syntax::tree::{Block, Expression, Field, ItemKind, Label, Slot};
use keela_target::name_for;
use keela_types::{Id, Type};
use wasm_encoder::{Instruction, ValType};

use crate::arithmetic;
use crate::function::Function;
use crate::module::{Program, Unit};
use crate::operations::Operation;
use crate::representation::{all_held, held};
use crate::write::parts::Part;
use crate::write::{Leave, Writer};

/// Compiles one function, and gives the number of its signature with it.
pub(crate) fn compile<'p>(program: &mut Program<'p>, unit: &Unit) -> (u32, Function) {
    match *unit {
        Unit::Start => start(program),
        Unit::Main(id) => main(program, id),
        Unit::Function(id, given) => function(program, id, given),
        Unit::Default(id, slot) => default(program, id, slot),
        Unit::Constant(id) => constant(program, id),
        Unit::Literal(index) => literal(program, index),
        Unit::Round(round) => program.compile_round(round),

        Unit::Arithmetic(operation) => {
            let signature = program.signature(&[ValType::I64, ValType::I64], &[ValType::I64]);

            (signature, arithmetic::compile(operation))
        }
    }
}

/// Every constant that something needs gets its value before the program begins.
fn start(program: &mut Program<'_>) -> (u32, Function) {
    let mut code = Function::new(0);

    for constant in program.known_constants() {
        code.emit(&Instruction::Call(constant));
        code.emit(&Instruction::Drop);
    }

    code.end();

    (program.signature(&[], &[]), code)
}

fn main(program: &mut Program<'_>, id: Id) -> (u32, Function) {
    let returns = program.signature_of(id).returns.clone();
    let function = program.unit(Unit::Function(id, 0));
    let mut code = Function::new(0);

    code.emit(&Instruction::Call(function));

    if held(&returns).is_some() {
        code.emit(&Instruction::Call(Operation::Finish as u32));
    }

    code.end();

    (program.signature(&[], &[]), code)
}

fn function(program: &mut Program<'_>, id: Id, given: usize) -> (u32, Function) {
    let checked = program.checked;
    let signature = program.signature_of(id);
    let takes = all_held(&signature.parameters);
    let gives = all_held([&signature.returns]);
    let number = program.signature(&takes[..given], &gives);

    if given < takes.len() {
        let mut code = Function::new(given);

        for parameter in 0..given {
            code.get(parameter as u32);
        }

        for slot in given..takes.len() {
            let default = program.unit(Unit::Default(id, slot));

            code.emit(&Instruction::Call(default));
        }

        let whole = program.unit(Unit::Function(id, takes.len()));

        code.emit(&Instruction::Call(whole));
        code.end();

        return (number, code);
    }

    let ItemKind::Function(function) = &checked.item(id).kind else {
        unreachable!("only functions have a signature");
    };

    let leave = Leave::Function(signature.returns.clone());
    let mut writer = Writer::new(program, id.file, takes.len(), leave);

    for (index, (slot, of)) in function.parameters.iter().zip(&signature.parameters).enumerate() {
        writer.name_given(&slot.name.text, index as u32, of.clone());
    }

    writer.function_body(&function.body, &signature.returns);

    (number, writer.finish())
}

fn default(program: &mut Program<'_>, id: Id, slot: usize) -> (u32, Function) {
    let checked = program.checked;

    let (slots, of): (&[Slot], Type) = match &checked.item(id).kind {
        ItemKind::Function(function) => {
            (&function.parameters, program.signature_of(id).parameters[slot].clone())
        }

        ItemKind::Record(record) => (&record.fields, program.field_type(id, slot)),
        _ => unreachable!("only functions and records have defaults"),
    };

    let value = slots[slot].default.as_ref().expect("only what has a default is left out");

    value_of(program, id.file, value, &of)
}

/// A function that only gives a value.
fn value_of<'p>(
    program: &mut Program<'p>,
    file: usize,
    value: &'p Expression,
    of: &Type,
) -> (u32, Function) {
    let number = program.signature(&[], &all_held([of]));
    let mut writer = Writer::new(program, file, 0, Leave::Nowhere);

    writer.write(value, Some(of));

    (number, writer.finish())
}

/// The first call works out the value, and the others only read it. A round of a parallel loop has
/// globals of its own, so the value is also kept outside of them.
fn constant(program: &mut Program<'_>, id: Id) -> (u32, Function) {
    use Instruction as I;

    let checked = program.checked;
    let of = checked.value(id);
    let holds = held(&of).unwrap_or(ValType::EXTERNREF);
    let number = program.signature(&[], &[holds]);
    let (value, is_there, index) = program.constant(id, holds);
    let mut writer = Writer::new(program, id.file, 0, Leave::Nowhere);
    let kept = writer.code.local(ValType::EXTERNREF);

    writer.code.emit(&I::GlobalGet(is_there));
    writer.code.when(None);
    writer.code.emit(&I::GlobalGet(value));
    writer.code.emit(&I::Return);
    writer.code.close();

    writer.code.emit(&I::I32Const(index as i32));
    writer.code.emit(&I::Call(Operation::Constant as u32));
    writer.code.emit(&I::LocalTee(kept));
    writer.code.emit(&I::RefIsNull);
    writer.code.when(None);

    match &checked.item(id).kind {
        ItemKind::Const(binding) => {
            writer.write(&binding.value, Some(&of));
            writer.code.emit(&I::GlobalSet(value));

            writer.code.emit(&I::I32Const(index as i32));
            writer.code.emit(&I::GlobalGet(value));
            writer.turn(&of, Some(&Type::Any), binding.value.span);
        }

        ItemKind::Block(block) => {
            writer.block(block);
            writer.code.emit(&I::GlobalSet(value));

            writer.code.emit(&I::I32Const(index as i32));
            writer.code.emit(&I::GlobalGet(value));
        }

        _ => unreachable!("only constants and blocks have a value"),
    }

    writer.code.emit(&I::Call(Operation::KeepConstant as u32));
    writer.code.emit(&I::Else);
    writer.code.get(kept);
    writer.turn(&Type::Any, Some(&of), checked.item(id).span);
    writer.code.emit(&I::GlobalSet(value));
    writer.code.close();

    writer.code.emit(&I::I32Const(1));
    writer.code.emit(&I::GlobalSet(is_there));
    writer.code.emit(&I::GlobalGet(value));

    (number, writer.finish())
}

/// A literal is made once, so one in a loop costs nothing more.
fn literal(program: &mut Program<'_>, index: u32) -> (u32, Function) {
    use Instruction as I;

    let global = program.global(ValType::EXTERNREF);
    let mut code = Function::new(0);

    code.emit(&I::GlobalGet(global));
    code.emit(&I::RefIsNull);
    code.when(None);
    code.emit(&I::I32Const(index as i32));
    code.emit(&I::Call(Operation::Literal as u32));
    code.emit(&I::GlobalSet(global));
    code.close();
    code.emit(&I::GlobalGet(global));
    code.end();

    (program.signature(&[], &[ValType::EXTERNREF]), code)
}

impl<'p> Program<'p> {
    /// A round takes what it sees around it in a list, and the item. It gives a value, or nothing
    /// when it went on early.
    fn compile_round(&mut self, index: usize) -> (u32, Function) {
        const REF: ValType = ValType::EXTERNREF;

        let round = self.rounds[index].clone();
        let number = self.signature(&[REF, REF], &[REF]);
        let mut writer = Writer::new(self, round.file, 2, Leave::Nowhere);

        writer.round(&round);

        (number, writer.finish())
    }

    pub fn field_type(&self, id: Id, index: usize) -> Type {
        self.checked.fields(id).nth(index).map_or(Type::Invalid, |(_, of)| of.clone())
    }
}

impl<'p> Writer<'_, 'p> {
    /// An agent, a setup, a skill, a hook, an MCP server, or a block inside of one.
    pub fn block(&mut self, block: &'p Block) {
        let span = block.kind.span;

        self.literal(Literal::Text(block.kind.text.clone()), span);

        match &block.label {
            Some(Label::Text(text)) => self.write(text, Some(&Type::Text)),

            Some(Label::Name(name)) => {
                self.literal(Literal::Text(name_for(&block.kind.text, &name.text)), span);
            }

            None => self.literal(Literal::Text(String::new()), span),
        }

        self.block_fields(&block.fields, span);
        self.operate(Operation::Block, span);
    }

    /// Hands the values between two braces over, after the number of what the image says of them.
    pub fn block_fields(&mut self, fields: &'p [Field], span: Span) {
        let mut parts = Vec::new();
        let mut notes = Vec::new();

        for field in fields {
            let (name, part, is_optional) = match field {
                Field::Block(inner) => (&inner.kind, Part::Inner(inner), false),

                Field::Value(name, value) => match self.optional(value) {
                    Some(inner) => (name, Part::Value(inner), true),
                    None => (name, Part::Value(value), false),
                },
            };

            let place = self.setup_place(name.span);

            parts.push(part);
            notes.push(FieldNote { name: name.text.clone(), is_optional, place });
        }

        let place = self.setup_place(span);
        let note = self.program.block_note(BlockNote { place, fields: notes });

        self.code.emit(&Instruction::I32Const(note as i32));
        self.gather(&parts, span);
    }

    /// What `optional(...)` holds, unless the program has a function of this name.
    fn optional(&self, value: &'p Expression) -> Option<&'p Expression> {
        if self.is_named("optional") { None } else { keela_types::optional(value) }
    }

    pub fn literal(&mut self, literal: Literal, span: Span) {
        let index = self.program.literal(literal);
        let literal = self.program.unit(Unit::Literal(index));

        self.at(span);
        self.code.emit(&Instruction::Call(literal));
    }
}
