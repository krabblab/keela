//! Expressions, and how their values are held.

use keela_host::Literal;
use keela_syntax::Span;

use keela_syntax::tree::{
    BinaryOperator, Expression, ExpressionKind, Field, Name, Piece, UnaryOperator,
};

use keela_types::{Id, Type, Unit as Measured};
use wasm_encoder::{Instruction, ValType};

use super::parts::Part;
use super::{Writer, is_never};
use crate::arithmetic::Arithmetic;
use crate::module::Unit;
use crate::operations::Operation;
use crate::representation::held;

impl<'p> Writer<'_, 'p> {
    /// Writes an expression whose value is held as `want` is. Without one, no value stays.
    pub fn write(&mut self, expression: &'p Expression, want: Option<&Type>) {
        let want = want.filter(|of| held(of).is_some());

        // The function is refused, so there is no use in making it even larger.
        if self.code.is_full() {
            return;
        }

        // What chooses or repeats lets each of its parts give the value in the right form.
        match &expression.kind {
            ExpressionKind::Group(inner) => self.write(inner, want),
            ExpressionKind::If(branches, last) => self.choose(branches, last.as_ref(), want),
            ExpressionKind::Match(value, arms) => self.fit_one(value, arms, want),

            ExpressionKind::For(each) => {
                let of = self.program.checked.type_of(expression);

                self.each(each, &of, want, expression.span);
            }

            ExpressionKind::Else(inner, fallback) => {
                self.fall_back(inner, fallback, want, expression.span);
            }

            _ => {
                let of = self.make(expression);

                self.turn(&of, want, expression.span);
            }
        }
    }

    /// Writes an expression, and says how its value is held.
    fn make(&mut self, expression: &'p Expression) -> Type {
        let span = expression.span;
        let of = self.program.checked.type_of(expression);

        match &expression.kind {
            ExpressionKind::Name(name) => return self.read(name, span),
            ExpressionKind::Number(digits) => return self.number(digits, span),

            ExpressionKind::Bool(value) => {
                self.code.emit(&Instruction::I32Const(i32::from(*value)))
            }

            ExpressionKind::None => self.literal(Literal::None, span),
            ExpressionKind::Text(pieces) => self.text(pieces, span),

            ExpressionKind::List(items) => {
                let items: Vec<_> = items.iter().map(Part::Value).collect();

                self.list_of(&items, span);
            }

            ExpressionKind::Map(entries) => {
                let parts = entries.iter().flat_map(|(key, value)| [key, value]);
                let parts: Vec<_> = parts.map(Part::Value).collect();

                self.gather(&parts, span);
                self.operate(Operation::Map, span);
            }

            ExpressionKind::Record(name, fields) => return self.record(&of, name, fields, span),
            ExpressionKind::Block(block) => self.block(block),
            ExpressionKind::Field(target, name) => return self.member(target, name, span),

            ExpressionKind::Call(function, given) => {
                return self.call_of(function, given, of, span);
            }

            ExpressionKind::Pass(inner) => return self.pass(inner, span),
            ExpressionKind::As(inner, _) => self.checked_as(inner, &of, span),
            ExpressionKind::With(inner, fields) => self.with(inner, fields, &of, span),

            ExpressionKind::Ask(agent, prompt) => {
                self.ask(agent, prompt, span);

                return Type::result(Type::Text);
            }

            ExpressionKind::Unary(operator, inner) => return self.unary(*operator, inner, span),

            ExpressionKind::Binary(operator, left, right) => {
                return self.binary(*operator, left, right, span);
            }

            ExpressionKind::TypeName(_)
            | ExpressionKind::Lambda(..)
            | ExpressionKind::Invalid
            | ExpressionKind::Group(_)
            | ExpressionKind::Else(..)
            | ExpressionKind::If(..)
            | ExpressionKind::Match(..)
            | ExpressionKind::For(_) => return Type::Invalid,
        }

        of
    }

    fn read(&mut self, name: &str, span: Span) -> Type {
        if let Some(variable) = self.variables.get(name).cloned() {
            self.code.get(variable.local);

            return variable.of;
        }

        if let Some(id) = self.item_named(name) {
            return self.item(id, span);
        }

        // A word such as `read` stands for itself where the checker expected it.
        self.literal(Literal::Text(name.to_owned()), span);

        Type::Any
    }

    /// The value of a constant, a named block, or a function.
    fn item(&mut self, id: Id, span: Span) -> Type {
        if let Some(signature) = self.program.checked.signature(id) {
            let index = self.program.in_table(id, &signature);

            self.code.emit(&Instruction::I32Const(index as i32));
            self.operate(Operation::Function, span);

            return Type::Function(signature);
        }

        let constant = self.program.unit(Unit::Constant(id));

        self.call(constant, span);

        self.program.checked.value(id)
    }

    fn number(&mut self, digits: &str, span: Span) -> Type {
        if let Ok(value) = digits.parse() {
            self.code.emit(&Instruction::I64Const(value));

            return Type::Int;
        }

        self.literal(Literal::Decimal(digits.to_owned()), span);

        Type::Decimal
    }

    fn text(&mut self, pieces: &'p [Piece], span: Span) {
        match pieces {
            [] => return self.literal(Literal::Text(String::new()), span),
            [Piece::Text(text, _)] => return self.literal(Literal::Text(text.clone()), span),

            _ => {}
        }

        let parts: Vec<_> = pieces
            .iter()
            .map(|piece| match piece {
                Piece::Text(text, span) => Part::Text(text, *span),
                Piece::Value(value) => Part::Value(value),
            })
            .collect();

        self.gather(&parts, span);
        self.operate(Operation::Text, span);
    }

    fn record(&mut self, of: &Type, name: &Name, fields: &'p [Field], span: Span) -> Type {
        let Type::Record(id, _) = of else {
            return Type::Invalid;
        };

        let mut order = self.places_of(*id, fields);
        let given: std::collections::HashSet<_> = order.iter().copied().collect();
        let mut parts = values_of(fields);
        let record = self.program.record(*id);

        for index in 0..self.program.checked.fields(*id).len() {
            if !given.contains(&(index as u32)) {
                order.push(index as u32);
                parts.push(Part::Default(*id, index, name.span));
            }
        }

        let order = self.program.order(order);

        self.code.emit(&Instruction::I32Const(record as i32));
        self.code.emit(&Instruction::I32Const(order as i32));
        self.gather(&parts, span);
        self.operate(Operation::Record, span);

        of.clone()
    }

    fn with(&mut self, inner: &'p Expression, fields: &'p [Field], of: &Type, span: Span) {
        self.write(inner, Some(&Type::Any));

        if let Type::Block(_) = of {
            self.block_fields(fields, span);
            self.operate(Operation::WithBlock, span);

            return;
        }

        let Type::Record(id, _) = of else {
            return;
        };

        let order = self.places_of(*id, fields);
        let order = self.program.order(order);

        self.code.emit(&Instruction::I32Const(order as i32));
        self.gather(&values_of(fields), span);
        self.operate(Operation::With, span);
    }

    fn places_of(&self, id: Id, fields: &[Field]) -> Vec<u32> {
        let named = fields.iter().filter_map(|field| match field {
            Field::Value(name, _) => self.program.checked.field(id, &name.text),
            Field::Block(_) => None,
        });

        named.map(|index| index as u32).collect()
    }

    fn member(&mut self, target: &'p Expression, name: &Name, span: Span) -> Type {
        let checked = self.program.checked;

        match &target.kind {
            ExpressionKind::TypeName(text) => {
                let Some(id) = self.item_named(text) else {
                    return Type::Invalid;
                };

                let index = self.program.choice(id, &name.text);

                self.code.emit(&Instruction::I32Const(index as i32));

                return Type::Enum(id, text.as_str().into());
            }

            ExpressionKind::Name(text) => {
                if let Some(id) = self.item_in(text, &name.text) {
                    return self.item(id, name.span);
                }
            }

            _ => {}
        }

        let of = checked.type_of(target);

        if let (Type::Int | Type::Decimal, Some(unit)) = (&of, Measured::named(&name.text)) {
            return self.amount(target, unit, span);
        }

        let (index, of) = match of {
            Type::Error => (usize::from(name.text == "place"), Type::Text),
            Type::Answer(answer) => answer.field(&name.text).unwrap_or((0, Type::Invalid)),

            Type::Record(id, _) => {
                let index = checked.field(id, &name.text).unwrap_or_default();

                (index, self.program.field_type(id, index))
            }

            _ => {
                self.write(target, None);

                return Type::Invalid;
            }
        };

        self.write(target, Some(&Type::Any));
        self.code.emit(&Instruction::I32Const(index as i32));
        self.take_out(Operation::Field, &of, span);

        of
    }

    /// A number with a unit. All of them are kept in the first one of their kind.
    fn amount(&mut self, number: &'p Expression, unit: &Measured, span: Span) -> Type {
        self.scalable(number, span);

        self.literal(Literal::Decimal(unit.size.to_owned()), span);
        self.code.emit(&Instruction::I32Const(measured(unit.measure) as i32));
        self.operate(Operation::Amount, span);

        Type::Amount(unit.measure)
    }

    /// Writes an amount, or a number as the Decimal that amounts are calculated with.
    fn scalable(&mut self, side: &'p Expression, span: Span) {
        let of = self.program.checked.type_of(side);

        self.write(side, Some(&of));

        if of == Type::Int {
            self.operate(Operation::IntDecimal, span);
        }
    }

    /// What another file calls so, as in `team.reviewer`.
    pub(super) fn item_in(&self, file: &str, name: &str) -> Option<Id> {
        let file = self.file_named(file)?;

        match self.program.checked.meaning(file, name) {
            Some(keela_types::Meaning::Item(id)) => Some(id),
            _ => None,
        }
    }

    fn unary(&mut self, operator: UnaryOperator, inner: &'p Expression, span: Span) -> Type {
        if operator == UnaryOperator::Not {
            self.write(inner, Some(&Type::Bool));
            self.code.emit(&Instruction::I32Eqz);

            return Type::Bool;
        }

        let of = self.program.checked.type_of(inner);

        // The smallest Int has no positive one that could be negated.
        if let ExpressionKind::Number(digits) = &inner.kind {
            return self.number(&format!("-{digits}"), span);
        }

        if of == Type::Int {
            self.code.emit(&Instruction::I64Const(0));
            self.write(inner, Some(&Type::Int));
            self.help(Arithmetic::Subtract, span);
        } else if is_never(&of) {
            self.write(inner, None);
        } else {
            self.write(inner, Some(&of));
            self.operate(Operation::Negate, span);
        }

        of
    }

    fn help(&mut self, operation: Arithmetic, span: Span) {
        let function = self.program.unit(Unit::Arithmetic(operation));

        self.call(function, span);
    }

    fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &'p Expression,
        right: &'p Expression,
        span: Span,
    ) -> Type {
        use BinaryOperator as Is;

        match operator {
            Is::Or | Is::And => {
                self.write(left, Some(&Type::Bool));
                self.code.when(Some(ValType::I32));

                if operator == Is::Or {
                    self.code.emit(&Instruction::I32Const(1));
                    self.code.emit(&Instruction::Else);
                    self.write(right, Some(&Type::Bool));
                } else {
                    self.write(right, Some(&Type::Bool));
                    self.code.emit(&Instruction::Else);
                    self.code.emit(&Instruction::I32Const(0));
                }

                self.code.close();

                Type::Bool
            }

            Is::To => {
                self.write(left, Some(&Type::Int));
                self.write(right, Some(&Type::Int));
                self.operate(Operation::Range, span);

                Type::list(Type::Int)
            }

            Is::Equal | Is::NotEqual => {
                self.compare_equal(left, right, span);

                if operator == Is::NotEqual {
                    self.code.emit(&Instruction::I32Eqz);
                }

                Type::Bool
            }

            _ => self.calculate(operator, left, right, span),
        }
    }

    fn compare_equal(&mut self, left: &'p Expression, right: &'p Expression, span: Span) {
        let checked = self.program.checked;
        let (first, second) = (checked.type_of(left), checked.type_of(right));

        let same = match (held(&first), held(&second)) {
            (Some(ValType::I64), Some(ValType::I64)) => Some(Instruction::I64Eq),
            (Some(ValType::I32), Some(ValType::I32)) => Some(Instruction::I32Eq),
            _ => None,
        };

        if let Some(same) = same {
            self.write(left, Some(&first));
            self.write(right, Some(&second));
            self.code.emit(&same);
        } else {
            self.write(left, Some(&Type::Any));
            self.write(right, Some(&Type::Any));
            self.operate(Operation::Equal, span);
        }
    }

    /// Writes a calculation, or a comparison of two numbers.
    fn calculate(
        &mut self,
        operator: BinaryOperator,
        left: &'p Expression,
        right: &'p Expression,
        span: Span,
    ) -> Type {
        use BinaryOperator as Is;

        let checked = self.program.checked;
        let sides = [checked.type_of(left), checked.type_of(right)];

        let of = if sides.iter().any(|side| matches!(side, Type::Amount(_))) {
            self.scalable(left, span);
            self.scalable(right, span);

            keela_types::calculated(operator, &sides[0], &sides[1]).unwrap_or(Type::Invalid)
        } else {
            let of = if sides.contains(&Type::Decimal) { Type::Decimal } else { Type::Int };

            self.write(left, Some(&of));
            self.write(right, Some(&of));

            of
        };

        if of == Type::Int {
            let compare = match operator {
                Is::Add => return self.helped(Arithmetic::Add, span),
                Is::Subtract => return self.helped(Arithmetic::Subtract, span),
                Is::Multiply => return self.helped(Arithmetic::Multiply, span),

                Is::Divide | Is::Remainder => {
                    self.at(span);

                    self.code.emit(&if operator == Is::Divide {
                        Instruction::I64DivS
                    } else {
                        Instruction::I64RemS
                    });

                    return Type::Int;
                }

                Is::Less => Instruction::I64LtS,
                Is::LessEqual => Instruction::I64LeS,
                Is::Greater => Instruction::I64GtS,
                _ => Instruction::I64GeS,
            };

            self.code.emit(&compare);

            return Type::Bool;
        }

        let compare = match operator {
            Is::Add => return self.calculated(Operation::Add, of, span),
            Is::Subtract => return self.calculated(Operation::Subtract, of, span),
            Is::Multiply => return self.calculated(Operation::Multiply, of, span),
            Is::Divide => return self.calculated(Operation::Divide, of, span),
            Is::Remainder => return self.calculated(Operation::Remainder, of, span),
            Is::Less => Instruction::I32LtS,
            Is::LessEqual => Instruction::I32LeS,
            Is::Greater => Instruction::I32GtS,
            _ => Instruction::I32GeS,
        };

        self.operate(Operation::Compare, span);
        self.code.emit(&Instruction::I32Const(0));
        self.code.emit(&compare);

        Type::Bool
    }

    fn helped(&mut self, operation: Arithmetic, span: Span) -> Type {
        self.help(operation, span);

        Type::Int
    }

    fn calculated(&mut self, operation: Operation, gives: Type, span: Span) -> Type {
        self.operate(operation, span);

        gives
    }
}

fn values_of(fields: &[Field]) -> Vec<Part<'_>> {
    let values = fields.iter().filter_map(|field| match field {
        Field::Value(_, value) => Some(Part::Value(value)),
        Field::Block(_) => None,
    });

    values.collect()
}

/// What the runtime calls the same kind of amount.
fn measured(of: keela_types::Measure) -> keela_host::Measure {
    use keela_host::Measure;
    use keela_types::Measure as Of;

    match of {
        Of::Duration => Measure::Duration,
        Of::Tokens => Measure::Tokens,
        Of::Usd => Measure::Usd,
        Of::Eur => Measure::Eur,
        Of::Gbp => Measure::Gbp,
    }
}
