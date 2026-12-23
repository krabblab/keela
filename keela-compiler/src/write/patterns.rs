//! Choosing between cases.

use keela_host::Literal;
use keela_syntax::Span;
use keela_syntax::tree::{Arm, Expression, Pattern, PatternKind};
use keela_types::Type;
use wasm_encoder::Instruction;

use super::{Variable, Writer};
use crate::function::Label;
use crate::operations::Operation;
use crate::representation::held;

impl<'p> Writer<'_, 'p> {
    pub(super) fn fit_one(&mut self, value: &'p Expression, arms: &'p [Arm], want: Option<&Type>) {
        if self.write_never(value) {
            return;
        }

        let of = self.program.checked.type_of(value);

        self.write(value, Some(&of));

        let value = self.keep(of);
        let end = self.code.block(want.and_then(held));

        for arm in arms {
            let next = self.code.block(None);

            self.scope(|writer| {
                if let [pattern] = arm.patterns.as_slice() {
                    writer.fit_pattern(pattern, &value, next);
                } else {
                    writer.fit_any(&arm.patterns, &value, next);
                }

                writer.body(&arm.body, want);
            });

            self.code.branch(end);
            self.code.close();
        }

        // One of them always fits.
        self.code.emit(&Instruction::Unreachable);
        self.code.close();
        self.release(&value);
    }

    /// Goes to `next` when none of these fits.
    fn fit_any(&mut self, patterns: &'p [Pattern], value: &Variable, next: Label) {
        let fits = self.code.block(None);

        for pattern in patterns {
            let other = self.code.block(None);

            self.scope(|writer| writer.fit_pattern(pattern, value, other));
            self.code.branch(fits);
            self.code.close();
        }

        self.code.branch(next);
        self.code.close();
    }

    /// Goes to `next` when the pattern does not fit, and names what it takes out when it does.
    fn fit_pattern(&mut self, pattern: &'p Pattern, value: &Variable, next: Label) {
        let span = pattern.span;

        match &pattern.kind {
            PatternKind::Anything => {}

            PatternKind::Name(name) if self.is_word(name, &value.of) => {
                self.fit_literal(Literal::Text(name.clone()), value, next, span);
            }

            PatternKind::Name(name) => self.name_given(name, value.local, value.of.clone()),

            PatternKind::None => {
                self.code.get(value.local);
                self.operate(Operation::Holds, span);
                self.code.branch_if(next);
            }

            PatternKind::Bool(wanted) => {
                self.code.get(value.local);

                if *wanted {
                    self.code.emit(&Instruction::I32Eqz);
                }

                self.code.branch_if(next);
            }

            PatternKind::Number(digits) => match digits.parse() {
                Ok(number) => {
                    self.code.get(value.local);
                    self.code.emit(&Instruction::I64Const(number));
                    self.code.emit(&Instruction::I64Ne);
                    self.code.branch_if(next);
                }

                Err(_) => self.fit_literal(Literal::Decimal(digits.clone()), value, next, span),
            },

            PatternKind::Text(text) => {
                self.fit_literal(Literal::Text(text.clone()), value, next, span);
            }

            PatternKind::Value(name, choice) => {
                let id = self.item_named(&name.text);
                let index = id.map_or(0, |id| self.program.choice(id, &choice.text));

                self.code.get(value.local);
                self.code.emit(&Instruction::I32Const(index as i32));
                self.code.emit(&Instruction::I32Ne);
                self.code.branch_if(next);
            }

            PatternKind::Inside(maker, inner) => {
                let is_failure = maker.text == "failed";

                self.code.get(value.local);
                self.operate(Operation::Holds, span);

                if !is_failure {
                    self.code.emit(&Instruction::I32Eqz);
                }

                self.code.branch_if(next);

                if inner.kind == PatternKind::Anything {
                    return;
                }

                let of = if is_failure {
                    Type::Error
                } else {
                    value.of.inside().cloned().unwrap_or(Type::Invalid)
                };

                self.code.get(value.local);
                self.take_out(Operation::Inside, &of, span);

                let taken = self.keep(of);

                // Its local ends with the arm, whatever name it gets.
                self.name("", taken.clone());
                self.fit_pattern(inner, &taken, next);
            }
        }
    }

    fn fit_literal(&mut self, literal: Literal, value: &Variable, next: Label, span: Span) {
        self.code.get(value.local);
        self.literal(literal, span);
        self.operate(Operation::Equal, span);
        self.code.emit(&Instruction::I32Eqz);
        self.code.branch_if(next);
    }
}
