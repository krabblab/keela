//! What can fail or be missing: `?`, `else`, and `as`.

use keela_host::Literal;
use keela_syntax::Span;
use keela_syntax::tree::{Expression, ExpressionKind, Fallback};
use keela_types::Type;
use wasm_encoder::{Instruction, ValType};

use super::{Leave, Writer};
use crate::operations::Operation;
use crate::representation::held;

impl<'p> Writer<'_, 'p> {
    /// Takes a value out of a result, or gives the failure to whoever called this function.
    pub(super) fn pass(&mut self, inner: &'p Expression, span: Span) -> Type {
        let given = match self.program.checked.type_of(inner) {
            Type::Result(given) => given.as_ref().clone(),

            _ => {
                self.write(inner, None);

                return Type::Invalid;
            }
        };

        self.write(inner, Some(&Type::Any));

        let result = self.keep(Type::Any);

        self.code.get(result.local);
        self.operate(Operation::Holds, span);
        self.code.emit(&Instruction::I32Eqz);
        self.code.when(None);
        self.code.get(result.local);

        if matches!(&self.leave, Leave::Function(of) if held(of).is_some()) {
            self.code.emit(&Instruction::Return);
        } else {
            // Only `main` can do this without returning a result.
            self.operate(Operation::Finish, span);
            self.code.emit(&Instruction::Unreachable);
        }

        self.code.close();

        if held(&given).is_some() {
            self.code.get(result.local);
            self.take_out(Operation::Inside, &given, span);
        }

        self.release(&result);

        given
    }

    pub(super) fn fall_back(
        &mut self,
        inner: &'p Expression,
        fallback: &'p Fallback,
        want: Option<&Type>,
        span: Span,
    ) {
        if self.write_never(inner) {
            return;
        }

        let of = self.program.checked.type_of(inner);

        self.write(inner, Some(&Type::Any));

        let result = self.keep(Type::Any);
        let end = self.code.block(want.and_then(held));

        self.code.get(result.local);
        self.operate(Operation::Holds, inner.span);
        self.code.when(None);

        if want.is_some() {
            let given = of.inside().cloned().unwrap_or(Type::Invalid);

            self.code.get(result.local);
            self.take_out(Operation::Inside, &given, inner.span);
            self.turn(&given, want, span);
        }

        self.code.branch(end);
        self.code.close();

        match fallback {
            Fallback::Value(value) => self.write(value, want),

            Fallback::Body(name, body) => self.scope(|writer| {
                if let (Some(name), Type::Result(_)) = (name, &of) {
                    writer.code.get(result.local);
                    writer.operate(Operation::Inside, name.span);

                    let error = writer.keep(Type::Error);

                    writer.name(&name.text, error);
                }

                writer.body(body, want);
            }),
        }

        self.code.close();
        self.release(&result);
    }

    /// Finds out whether a value is of a type.
    pub(super) fn checked_as(&mut self, inner: &'p Expression, result: &Type, span: Span) {
        let of = result.inside().cloned().unwrap_or(Type::Invalid);
        let shape = self.program.shape(&of);

        self.write(inner, Some(&Type::Any));
        self.code.emit(&Instruction::I32Const(shape as i32));
        self.place(span);
        self.operate(Operation::Fit, span);
    }

    /// Writes where in the source something stands, for a failure that begins there.
    pub(super) fn place(&mut self, span: Span) {
        let place = self.program.place_text(self.file, span);

        self.literal(Literal::Text(place), span);
    }
}

/// An expression without the parentheses around it.
pub(super) fn unwrapped(expression: &Expression) -> &Expression {
    let mut inner = expression;

    while let ExpressionKind::Group(deeper) = &inner.kind {
        inner = deeper;
    }

    inner
}
