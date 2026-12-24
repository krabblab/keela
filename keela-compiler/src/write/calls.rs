//! Calls: of functions, of what every value can do, and of small functions given to them.

use std::rc::Rc;

use keela_host::Literal;
use keela_syntax::Span;
use keela_syntax::tree::{Body, Expression, ExpressionKind, LambdaBody, Name, Piece};
use keela_types::{Id, Signature, Type, function_of};
use wasm_encoder::{Instruction, ValType};

use super::failures::unwrapped;
use super::parts::Part;
use super::{Leave, Variable, Writer};
use crate::module::Unit;
use crate::operations::Operation;
use crate::representation::{all_held, held};

/// What stands for a small function that is never called.
static NO_BODY: LambdaBody =
    LambdaBody::Body(Body { statements: Vec::new(), span: Span { start: 0, end: 0 }, height: 0 });

/// A function that a list calls for its items.
enum Small<'p> {
    /// It becomes a part of the function around it.
    Inline(&'p [Name], &'p LambdaBody),
    Known(Id, Rc<Signature>),
    /// One that a variable holds, by its number in the table.
    Held(Variable, Rc<Signature>),
}

impl<'p> Writer<'_, 'p> {
    /// Writes a call that gives `of`, and says how its value is held.
    pub(super) fn call_of(
        &mut self,
        function: &'p Expression,
        given: &'p [Expression],
        of: Type,
        span: Span,
    ) -> Type {
        if let ExpressionKind::Name(name) = &function.kind
            && !self.variables.contains_key(name.as_str())
            && self.program.checked.meaning(self.file, name).is_none()
        {
            return self.call_of_language(name, given, of, span);
        }

        if let ExpressionKind::Field(target, name) = &function.kind
            && let ExpressionKind::Name(group) = &target.kind
            && !self.variables.contains_key(group.as_str())
            && self.program.checked.meaning(self.file, group).is_none()
            && let Some((_, signature)) = function_of(group, &name.text)
            && let Some(operation) = Operation::of_value(group, &name.text)
        {
            self.arguments(given, &signature);

            // The runtime knows what to do without the others.
            for _ in given.len()..signature.parameters.len() {
                self.literal(Literal::None, span);
            }

            self.place(span);
            self.operate(operation, span);

            return signature.returns;
        }

        if let Some(id) = self.known_function(function) {
            let signature = self.program.signature_of(id);

            self.arguments(given, &signature);

            let unit = self.program.unit(Unit::Function(id, given.len()));

            self.call(unit, span);

            return signature.returns.clone();
        }

        if let ExpressionKind::Field(target, name) = &function.kind
            && !self.is_in_file(target, name)
        {
            return self.method(target, name, given, of, span);
        }

        let Type::Function(signature) = self.program.checked.type_of(function) else {
            self.write(function, None);

            return Type::Invalid;
        };

        let index = self.held_function(function);

        self.arguments(given, &signature);
        self.call_held(&index, &signature, given.len(), span);
        self.release(&index);

        signature.returns.clone()
    }

    fn call_of_language(
        &mut self,
        name: &str,
        given: &'p [Expression],
        of: Type,
        span: Span,
    ) -> Type {
        let Some(value) = given.first() else {
            return Type::Invalid;
        };

        if name == "secret" {
            self.literal(Literal::Secret(secret_in(value).to_owned()), span);

            return of;
        }

        self.write(value, Some(&Type::Any));

        match name {
            "print" => self.operate(Operation::Print, span),
            "some" => self.operate(Operation::Some, span),
            "ok" => self.operate(Operation::Ok, span),

            _ => {
                self.place(span);
                self.operate(Operation::Failed, span);
            }
        }

        of
    }

    /// The function that an expression names directly.
    fn known_function(&self, expression: &Expression) -> Option<Id> {
        let id = match &unwrapped(expression).kind {
            ExpressionKind::Name(name) => self.item_named(name),

            ExpressionKind::Field(target, name) => match &target.kind {
                ExpressionKind::Name(file) => self.item_in(file, &name.text),
                _ => None,
            },

            _ => None,
        };

        id.filter(|id| self.program.checked.signature(*id).is_some())
    }

    fn is_in_file(&self, target: &Expression, name: &Name) -> bool {
        matches!(&target.kind, ExpressionKind::Name(file) if self.item_in(file, &name.text).is_some())
    }

    fn arguments(&mut self, given: &'p [Expression], signature: &Signature) {
        for (value, of) in given.iter().zip(&signature.parameters) {
            self.write(value, Some(of));
            self.code.wait();
        }

        self.code.taken(given.len().min(signature.parameters.len()));
    }

    /// Writes the number of a function that is a value.
    fn held_function(&mut self, function: &'p Expression) -> Variable {
        self.write(function, Some(&Type::Any));
        self.operate(Operation::AsWord, function.span);

        // A Bool is held in the same way as this number.
        self.keep(Type::Bool)
    }

    fn call_held(&mut self, index: &Variable, signature: &Signature, given: usize, span: Span) {
        let takes = all_held(&signature.parameters[..given]);
        let gives = all_held([&signature.returns]);
        let type_index = self.program.signature(&takes, &gives);

        self.code.get(index.local);

        // The table has one function for each number of values that can be given.
        self.code.emit(&Instruction::I32Const((given - signature.needed) as i32));
        self.code.emit(&Instruction::I32Add);
        self.at(span);
        self.code.emit(&Instruction::CallIndirect { type_index, table_index: 0 });
    }

    fn method(
        &mut self,
        target: &'p Expression,
        name: &Name,
        given: &'p [Expression],
        gives: Type,
        span: Span,
    ) -> Type {
        let of = self.program.checked.type_of(target);

        let kind = match &of {
            Type::Text => "text",
            Type::Int => "int",
            Type::Decimal => "decimal",
            Type::Map(_) => "map",

            Type::List(_) => match (name.text.as_str(), given) {
                ("filter" | "find" | "any" | "all" | "map", [small]) => {
                    self.go_through(target, &name.text, small, &gives, span);

                    return gives;
                }

                ("fold", [start, step]) => return self.fold(target, start, step),
                _ => "list",
            },

            _ => {
                self.write(target, None);

                return Type::Invalid;
            }
        };

        if let ("list", "add", [item]) = (kind, name.text.as_str(), given) {
            self.write(target, Some(&of));
            self.gather(&[Part::Value(item)], span);
            self.operate(Operation::ListMore, span);

            return gives;
        }

        let Some(operation) = Operation::of_value(kind, &name.text) else {
            return Type::Invalid;
        };

        self.write(target, Some(&of));

        for (value, takes) in given.iter().zip(&operation.signature().0[1..]) {
            let of = if *takes == ValType::I64 { Type::Int } else { Type::Any };

            self.write(value, Some(&of));
        }

        self.operate(operation, span);

        gives
    }

    /// What calls a small function for each item and is ready with the last one, or before.
    fn go_through(
        &mut self,
        list: &'p Expression,
        name: &str,
        small: &'p Expression,
        of: &Type,
        span: Span,
    ) {
        let gives = match of.inside() {
            Some(of) if !super::is_never(of) => of.clone(),
            _ => Type::Any,
        };

        let small_span = small.span;
        let items = self.items(list);

        match name {
            "any" | "all" => {
                self.code.emit(&Instruction::I32Const(i32::from(name == "all")));
            }

            "find" => self.literal(Literal::None, span),
            _ => self.list_of(&[], span),
        }

        let result = self.keep(if matches!(name, "any" | "all") { Type::Bool } else { Type::Any });

        let small = self.small(small);

        self.walk(items, |writer, item, around| {
            if name == "map" {
                writer.apply(&small, &[item], &gives, small_span);
                writer.collect(&result, &gives, span);

                return;
            }

            writer.apply(&small, &[item], &Type::Bool, small_span);

            if name == "all" {
                writer.code.emit(&Instruction::I32Eqz);
            }

            writer.code.when(None);

            match name {
                "any" | "all" => {
                    writer.code.emit(&Instruction::I32Const(i32::from(name == "any")));
                    writer.code.set(result.local);
                }

                "find" => {
                    writer.code.get(item.local);
                    writer.turn(&item.of, Some(&Type::Any), span);
                    writer.operate(Operation::Some, span);
                    writer.code.set(result.local);
                }

                _ => {
                    writer.code.get(item.local);
                    writer.collect(&result, &item.of, span);
                }
            }

            if name != "filter" {
                writer.code.branch(around.end);
            }

            writer.code.close();
        });

        self.release_small(&small);
        self.code.get(result.local);
        self.release(&result);
    }

    fn fold(&mut self, list: &'p Expression, start: &'p Expression, step: &'p Expression) -> Type {
        let of = self.program.checked.type_of(start);

        let items = self.items(list);

        self.write(start, Some(&of));

        let whole = self.keep(of);
        let small = self.small(step);

        self.walk(items, |writer, item, _| {
            writer.apply(&small, &[&whole, item], &whole.of, step.span);
            writer.code.set(whole.local);
        });

        self.release_small(&small);
        self.code.get(whole.local);
        self.release(&whole);

        whole.of
    }

    fn small(&mut self, given: &'p Expression) -> Small<'p> {
        if let ExpressionKind::Lambda(names, body) = &unwrapped(given).kind {
            return Small::Inline(names, body);
        }

        if let Some(id) = self.known_function(given) {
            return Small::Known(id, self.program.signature_of(id));
        }

        match self.program.checked.type_of(given) {
            Type::Function(signature) => Small::Held(self.held_function(given), signature),

            // It leaves before there is a function.
            _ => {
                self.write(given, None);

                Small::Inline(&[], &NO_BODY)
            }
        }
    }

    fn release_small(&mut self, small: &Small<'p>) {
        if let Small::Held(index, _) = small {
            self.release(index);
        }
    }

    /// Calls a small function with values that somebody else keeps, and wants something back.
    fn apply(&mut self, small: &Small<'p>, given: &[&Variable], want: &Type, span: Span) {
        let (id, signature) = match small {
            Small::Inline(names, body) => return self.inline(names, body, given, want),
            Small::Known(id, signature) => (Some(*id), signature),
            Small::Held(_, signature) => (None, signature),
        };

        for (value, of) in given.iter().zip(&signature.parameters) {
            self.code.get(value.local);
            self.turn(&value.of, Some(of), span);
        }

        match (id, small) {
            (None, Small::Held(index, _)) => self.call_held(index, signature, given.len(), span),

            (Some(id), _) => {
                let unit = self.program.unit(Unit::Function(id, given.len()));

                self.call(unit, span);
            }

            _ => {}
        }

        self.turn(&signature.returns, Some(want), span);
    }

    fn inline(
        &mut self,
        names: &'p [Name],
        body: &'p LambdaBody,
        given: &[&Variable],
        want: &Type,
    ) {
        let loops = std::mem::take(&mut self.loops);

        self.scope(|writer| {
            for (name, value) in names.iter().zip(given) {
                writer.name_given(&name.text, value.local, value.of.clone());
            }

            let of = held(want).unwrap_or(ValType::EXTERNREF);
            let result = Variable { local: writer.code.local(of), of: want.clone() };
            let end = writer.code.block(None);
            let leave = Leave::Small { result: result.clone(), end };
            let around = std::mem::replace(&mut writer.leave, leave);

            match body {
                LambdaBody::Value(value) => {
                    writer.write(value, Some(want));
                    writer.code.set(result.local);
                }

                LambdaBody::Body(body) => {
                    writer.body(body, None);
                    writer.code.emit(&Instruction::Unreachable);
                }
            }

            writer.code.close();
            writer.leave = around;
            writer.code.get(result.local);
            writer.release(&result);
        });

        self.loops = loops;
    }
}

/// The name of a secret, which the checker made sure is written out.
fn secret_in(name: &Expression) -> &str {
    match &unwrapped(name).kind {
        ExpressionKind::Text(pieces) => match pieces.as_slice() {
            [Piece::Text(text, _)] => text,
            _ => "",
        },

        _ => "",
    }
}
