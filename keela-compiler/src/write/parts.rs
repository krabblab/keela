//! Values that go into a list, a text, or a record together.

use keela_host::Literal;
use keela_syntax::Span;
use keela_syntax::tree::{Block, Expression};
use keela_types::{Id, Type};
use wasm_encoder::{Instruction, ValType};

use super::{Variable, Writer, is_never};
use crate::module::Unit;
use crate::operations::Operation;
use crate::representation::held;

/// How many are made before they are handed over. All of them are held at the same time, and more
/// would make the function slow.
const TOGETHER: usize = 32;

#[derive(Debug, Clone)]
pub(crate) enum Part<'p> {
    Value(&'p Expression),
    Text(&'p str, Span),
    Held(Variable),
    /// A block inside of another one.
    Inner(&'p Block),
    /// What a field holds that nobody gave a value.
    Default(Id, usize, Span),
}

impl<'p> Writer<'_, 'p> {
    /// Writes a list with these items.
    pub(super) fn list_of(&mut self, parts: &[Part<'p>], span: Span) {
        let mut parts = parts.chunks(TOGETHER);

        self.hand_over(parts.next().unwrap_or_default(), span);
        self.operate(Operation::List, span);

        for more in parts {
            self.hand_over(more, span);
            self.operate(Operation::ListMore, span);
        }
    }

    /// Hands values over to the runtime, and leaves their number for what takes them from there.
    pub(crate) fn gather(&mut self, parts: &[Part<'p>], span: Span) {
        if parts.len() <= TOGETHER {
            return self.hand_over(parts, span);
        }

        self.list_of(parts, span);
        self.operate(Operation::Spread, span);
        self.code.emit(&Instruction::I32Const(parts.len() as i32));
    }

    fn hand_over(&mut self, parts: &[Part<'p>], span: Span) {
        // All of them are made first. One that leaves the function would otherwise leave the ones
        // before it with the runtime.
        let types: Vec<_> = parts
            .iter()
            .map(|part| {
                let of = self.part(part);

                self.code.wait();

                of
            })
            .collect();

        self.code.taken(parts.len());

        for of in types.iter().rev() {
            self.push(of, span);
        }

        self.code.emit(&Instruction::I32Const(parts.len() as i32));
    }

    fn part(&mut self, part: &Part<'p>) -> Type {
        match part {
            Part::Value(value) => {
                let of = self.natural(value);

                self.write(value, Some(&of));

                of
            }

            Part::Text(text, span) => {
                self.literal(Literal::Text((*text).to_owned()), *span);

                Type::Text
            }

            Part::Held(variable) => {
                self.code.get(variable.local);

                variable.of.clone()
            }

            Part::Inner(block) => {
                self.block(block);

                Type::Any
            }

            Part::Default(id, index, span) => {
                let default = self.program.unit(Unit::Default(*id, *index));

                self.call(default, *span);

                self.program.field_type(*id, *index)
            }
        }
    }

    /// The type of a value that can stay as it is until something takes it.
    pub(super) fn natural(&self, value: &Expression) -> Type {
        let of = self.program.checked.type_of(value);

        if is_never(&of) { Type::Any } else { of }
    }

    /// Hands the value over that was just made.
    pub(super) fn push(&mut self, of: &Type, span: Span) {
        match (held(of), of) {
            (Some(ValType::I64), _) => self.operate(Operation::PushInt, span),

            (Some(ValType::I32), Type::Enum(id, _)) => {
                let choices = self.program.choices(*id);

                self.code.emit(&Instruction::I32Const(choices as i32));
                self.operate(Operation::PushChoice, span);
            }

            (Some(ValType::I32), _) => self.operate(Operation::PushBool, span),
            _ => self.operate(Operation::Push, span),
        }
    }

    /// Adds the value that was just made to a list.
    pub(super) fn collect(&mut self, list: &Variable, of: &Type, span: Span) {
        self.push(of, span);
        self.code.get(list.local);
        self.code.emit(&Instruction::I32Const(1));
        self.operate(Operation::ListMore, span);
        self.code.set(list.local);
    }

    pub(super) fn empty_list(&mut self, span: Span) -> Variable {
        self.list_of(&[], span);

        self.keep(Type::Any)
    }

    /// Takes something out of what was just made, and says how it is held.
    pub(super) fn take_out(&mut self, operation: Operation, of: &Type, span: Span) {
        self.operate(operation.giving(held(of)), span);

        if is_never(of) {
            self.code.emit(&Instruction::Unreachable);
        }
    }
}
