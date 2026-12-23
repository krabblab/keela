//! Statements, in the order in which they run.

use keela_host::Literal;
use keela_syntax::Span;
use keela_syntax::tree::{Binding, Body, Expression, Name, Statement, StatementKind, Target};
use keela_types::Type;
use wasm_encoder::{Instruction, ValType};

use super::parts::Part;
use super::{Leave, Loop, Variable, Writer, is_never};
use crate::operations::Operation;
use crate::representation::held;

impl<'p> Writer<'_, 'p> {
    /// Writes the whole body of a function.
    pub fn function_body(&mut self, body: &'p Body, returns: &Type) {
        self.body(body, None);

        // Whatever returns a value has done so before it gets here.
        match returns {
            Type::Nothing => {}
            Type::Result(inner) if **inner == Type::Nothing => self.success(body.span),
            _ => self.code.emit(&Instruction::Unreachable),
        }
    }

    /// Makes the result of a function that only says that it worked.
    fn success(&mut self, span: Span) {
        self.literal(Literal::Nothing, span);
        self.operate(Operation::Ok, span);
    }

    /// Writes what stands between two braces. When a value is wanted, the last line gives it.
    pub(super) fn body(&mut self, body: &'p Body, want: Option<&Type>) {
        self.scope(|writer| {
            let mut statements = body.statements.iter();

            if let Some(of) = want {
                let last = statements.next_back();

                statements.for_each(|statement| writer.statement(statement));

                match last.map(|last| &last.kind) {
                    Some(StatementKind::Expression(value)) => writer.write(value, Some(of)),

                    _ => {
                        last.into_iter().for_each(|statement| writer.statement(statement));
                        writer.code.emit(&Instruction::Unreachable);
                    }
                }
            } else {
                statements.for_each(|statement| writer.statement(statement));
            }
        });
    }

    fn statement(&mut self, statement: &'p Statement) {
        // A loop without an end stops at its own first line.
        self.at(statement.span);

        match &statement.kind {
            StatementKind::Const(binding) | StatementKind::Var(binding) => self.binding(binding),
            StatementKind::Assign(target, value) => self.assign(target, value, statement.span),
            StatementKind::Return(value) => self.leave(value.as_ref(), statement.span),
            StatementKind::Break => self.leave_loop(true),
            StatementKind::Continue => self.leave_loop(false),
            StatementKind::While(condition, body) => self.repeat(condition, body),
            StatementKind::Expression(expression) => self.write(expression, None),
        }
    }

    fn binding(&mut self, binding: &'p Binding) {
        let checked = self.program.checked;

        let of = match &binding.annotation {
            Some(annotation) => checked.written(annotation),
            None => checked.type_of(&binding.value),
        };

        self.write(&binding.value, Some(&of));

        let variable = self.keep(of);

        self.name(&binding.name.text, variable);
    }

    fn assign(&mut self, target: &Target, value: &'p Expression, span: Span) {
        let (name, fields) = match target {
            Target::Path(path) => path.split_first().expect("a path has a name"),
            Target::Nothing => return self.write(value, None),
        };

        let variable = self.variables[name.text.as_str()].clone();

        if fields.is_empty() {
            self.write(value, Some(&variable.of));
            self.code.set(variable.local);

            return;
        }

        self.assign_field(&variable, fields, value, span);
    }

    /// Makes a new record for each one on the way to a field, because records never change.
    fn assign_field(
        &mut self,
        variable: &Variable,
        fields: &[Name],
        value: &'p Expression,
        span: Span,
    ) {
        let of = self.natural(value);

        self.write(value, Some(&of));

        let mut new = self.keep(of);
        let mut whole = Variable { local: self.code.local(ValType::EXTERNREF), of: Type::Any };
        let mut of = variable.of.clone();
        let mut path = Vec::new();

        self.code.get(variable.local);
        self.code.set(whole.local);

        for (depth, name) in fields.iter().enumerate() {
            let Type::Record(id, _) = of else {
                self.code.emit(&Instruction::Unreachable);

                return;
            };

            let index = self.program.checked.field(id, &name.text).unwrap_or_default();

            of = self.program.field_type(id, index);
            path.push((whole.clone(), index as u32));

            if depth + 1 < fields.len() {
                self.code.get(whole.local);
                self.code.emit(&Instruction::I32Const(index as i32));
                self.operate(Operation::Field, name.span);

                whole = self.keep(Type::Any);
            }
        }

        for (whole, index) in path.into_iter().rev() {
            let order = self.program.order(vec![index]);

            self.code.get(whole.local);
            self.code.emit(&Instruction::I32Const(order as i32));
            self.gather(&[Part::Held(new.clone())], span);
            self.operate(Operation::With, span);
            self.release(&new);
            self.release(&whole);

            new = self.keep(Type::Any);
        }

        self.code.get(new.local);
        self.code.set(variable.local);
        self.release(&new);
    }

    fn leave(&mut self, value: Option<&'p Expression>, span: Span) {
        match self.leave.clone() {
            Leave::Nowhere => self.code.emit(&Instruction::Unreachable),

            Leave::Function(of) => {
                match value {
                    Some(value) => self.write(value, Some(&of)),
                    None if held(&of).is_some() => self.success(span),

                    None => {}
                }

                self.code.emit(&Instruction::Return);
            }

            Leave::Small { result, end } => {
                if let Some(value) = value {
                    self.write(value, Some(&result.of));
                    self.code.set(result.local);
                }

                self.code.branch(end);
            }
        }
    }

    fn leave_loop(&mut self, ends: bool) {
        match self.loops.last() {
            Some(Loop::Here { end, .. }) if ends => self.code.branch(*end),
            Some(Loop::Here { again, .. }) => self.code.branch(*again),

            Some(Loop::Round) => {
                self.no_value();
                self.code.emit(&Instruction::Return);
            }

            None => self.code.emit(&Instruction::Unreachable),
        }
    }

    /// `while`
    fn repeat(&mut self, condition: &'p Expression, body: &'p Body) {
        let end = self.code.block(None);
        let again = self.code.repeat();

        self.write(condition, Some(&Type::Bool));
        self.code.emit(&Instruction::I32Eqz);
        self.code.branch_if(end);

        self.loops.push(Loop::Here { again, end });
        self.body(body, None);
        self.loops.pop();

        self.code.branch(again);
        self.code.close();
        self.code.close();
    }

    /// Writes the branches of an `if`. The first whose condition holds gives the value.
    pub(super) fn choose(
        &mut self,
        branches: &'p [(Expression, Body)],
        last: Option<&'p Body>,
        want: Option<&Type>,
    ) {
        let end = self.code.block(want.and_then(held));

        for (condition, body) in branches {
            let next = self.code.block(None);

            self.write(condition, Some(&Type::Bool));
            self.code.emit(&Instruction::I32Eqz);
            self.code.branch_if(next);
            self.body(body, want);
            self.code.branch(end);
            self.code.close();
        }

        match last {
            Some(body) => self.body(body, want),
            None if want.is_some() => self.code.emit(&Instruction::Unreachable),

            None => {}
        }

        self.code.close();
    }

    /// Writes something that leaves before it has a value, and so does all that needs the value.
    pub(super) fn write_never(&mut self, expression: &'p Expression) -> bool {
        let is_never = is_never(&self.program.checked.type_of(expression));

        if is_never {
            self.write(expression, None);
            self.code.emit(&Instruction::Unreachable);
        }

        is_never
    }
}
