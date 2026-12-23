//! Going through a list, one item after the other or several at the same time.

use std::collections::HashSet;

use keela_syntax::Span;
use keela_syntax::tree::{BinaryOperator, Expression, ExpressionKind, For};
use keela_types::{Type, names_in};
use wasm_encoder::{HeapType, Instruction, ValType};

use super::failures::unwrapped;
use super::parts::Part;
use super::{Loop, Variable, Writer};
use crate::function::Label;
use crate::module::Round;
use crate::operations::Operation;
use crate::representation::held;

/// What a loop goes through, made before the loop begins.
pub(super) enum Items {
    List {
        whole: Variable,
        of: Type,
        span: Span,
    },
    /// The numbers of a range, which needs no list.
    Range {
        first: Variable,
        last: Variable,
    },
    /// The program leaves before there is a list.
    Never,
}

/// How the body of a loop leaves it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Around {
    pub again: Label,
    pub end: Label,
}

impl<'p> Writer<'_, 'p> {
    pub(super) fn each(&mut self, each: &'p For, of: &Type, want: Option<&Type>, span: Span) {
        if each.parallel {
            return self.parallel(each, want, span);
        }

        let items = self.items(&each.items);

        let result = want.map(|_| self.empty_list(span));

        let gives = match of.inside() {
            Some(of) if !super::is_never(of) => of.clone(),
            _ => Type::Any,
        };

        self.walk(items, |writer, item, around| {
            writer.loops.push(Loop::Here { again: around.again, end: around.end });

            writer.scope(|writer| {
                writer.name_given(&each.item.text, item.local, item.of.clone());

                if let Some(result) = &result {
                    writer.body(&each.body, Some(&gives));
                    writer.collect(result, &gives, span);
                } else {
                    writer.body(&each.body, None);
                }
            });

            writer.loops.pop();
        });

        if let Some(result) = result {
            self.code.get(result.local);
            self.release(&result);
        }
    }

    /// Makes what a loop goes through.
    pub(super) fn items(&mut self, list: &'p Expression) -> Items {
        if self.write_never(list) {
            return Items::Never;
        }

        if let ExpressionKind::Binary(BinaryOperator::To, first, last) = &unwrapped(list).kind {
            self.write(first, Some(&Type::Int));

            let first = self.keep(Type::Int);

            self.write(last, Some(&Type::Int));

            return Items::Range { first, last: self.keep(Type::Int) };
        }

        let of = self.program.checked.type_of(list).inside().cloned().unwrap_or(Type::Any);

        // Nothing is ever in a list whose items are not known.
        let of = if super::is_never(&of) { Type::Any } else { of };

        self.write(list, Some(&Type::Any));

        Items::List { whole: self.keep(Type::Any), of, span: list.span }
    }

    /// Writes a loop.
    pub(super) fn walk(&mut self, items: Items, within: impl FnOnce(&mut Self, &Variable, Around)) {
        match items {
            Items::List { whole, of, span } => self.walk_list(&whole, of, span, within),
            Items::Range { first, last } => self.count(&first, &last, within),

            Items::Never => {}
        }
    }

    fn walk_list(
        &mut self,
        whole: &Variable,
        of: Type,
        span: Span,
        within: impl FnOnce(&mut Self, &Variable, Around),
    ) {
        self.code.get(whole.local);
        self.operate(Operation::ListLength, span);

        let length = self.keep(Type::Int);

        self.code.emit(&Instruction::I64Const(0));

        let index = self.keep(Type::Int);
        let end = self.code.block(None);
        let next = self.code.repeat();

        self.code.get(index.local);
        self.code.get(length.local);
        self.code.emit(&Instruction::I64GeS);
        self.code.branch_if(end);

        self.code.get(whole.local);
        self.code.get(index.local);
        self.take_out(Operation::ListItem, &of, span);

        let item = self.keep(of);
        let again = self.code.block(None);

        within(self, &item, Around { again, end });

        self.code.close();
        self.add_one(&index);
        self.code.branch(next);
        self.code.close();
        self.code.close();

        for variable in [whole, &length, &index, &item] {
            self.release(variable);
        }
    }

    fn count(
        &mut self,
        number: &Variable,
        last: &Variable,
        within: impl FnOnce(&mut Self, &Variable, Around),
    ) {
        let end = self.code.block(None);

        self.code.get(number.local);
        self.code.get(last.local);
        self.code.emit(&Instruction::I64GtS);
        self.code.branch_if(end);

        let next = self.code.repeat();
        let again = self.code.block(None);

        within(self, number, Around { again, end });

        self.code.close();

        // Looking before counting on lets a range end with the largest Int.
        self.code.get(number.local);
        self.code.get(last.local);
        self.code.emit(&Instruction::I64Eq);
        self.code.branch_if(end);
        self.add_one(number);
        self.code.branch(next);
        self.code.close();
        self.code.close();

        self.release(number);
        self.release(last);
    }

    fn add_one(&mut self, number: &Variable) {
        self.code.get(number.local);
        self.code.emit(&Instruction::I64Const(1));
        self.code.emit(&Instruction::I64Add);
        self.code.set(number.local);
    }

    fn parallel(&mut self, each: &'p For, want: Option<&Type>, span: Span) {
        if self.write_never(&each.items) {
            return;
        }

        let around = self.seen_by(each);
        let items = self.program.checked.type_of(&each.items);

        let round = self.program.round(Round {
            file: self.file,
            each,
            item: items.inside().cloned().unwrap_or(Type::Any),
            gives: want.is_some(),
            around: around.iter().map(|(name, variable)| (*name, variable.of.clone())).collect(),
        });

        self.code.emit(&Instruction::I32Const(round as i32));

        let around: Vec<_> = around.into_iter().map(|(_, seen)| Part::Held(seen)).collect();

        self.list_of(&around, span);
        self.write(&each.items, Some(&Type::Any));
        self.operate(Operation::Parallel, span);

        if want.is_none() {
            self.code.emit(&Instruction::Drop);
        }
    }

    /// The variables around a loop that its body reads.
    fn seen_by(&self, each: &For) -> Vec<(&'p str, Variable)> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();

        names_in(&each.body, &mut |name| {
            if let Some((name, variable)) = self.variables.get_key_value(name)
                && !super::is_never(&variable.of)
                && seen.insert(*name)
            {
                found.push((*name, variable.clone()));
            }
        });

        found
    }

    /// Writes the function for one round of a parallel loop.
    pub fn round(&mut self, round: &Round<'p>) {
        let span = round.each.item.span;

        for (index, (name, of)) in round.around.iter().enumerate() {
            self.code.get(0);
            self.code.emit(&Instruction::I64Const(index as i64));
            self.take_out(Operation::ListItem, of, span);

            let variable = self.keep(of.clone());

            self.name(name, variable);
        }

        self.code.get(1);
        self.turn(&Type::Any, Some(&round.item), span);

        let item = self.keep(round.item.clone());

        self.name(&round.each.item.text, item);
        self.loops.push(Loop::Round);

        if round.gives {
            self.body(&round.each.body, Some(&Type::Any));
        } else {
            self.body(&round.each.body, None);
            self.no_value();
        }
    }

    /// What a round gives that went on early.
    pub(super) fn no_value(&mut self) {
        self.code.emit(&Instruction::RefNull(HeapType::EXTERN));

        debug_assert_eq!(held(&Type::Any), Some(ValType::EXTERNREF));
    }
}
