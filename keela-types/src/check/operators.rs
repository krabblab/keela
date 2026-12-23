//! Calculations and comparisons.

use keela_syntax::tree::{BinaryOperator, Expression, ExpressionKind, UnaryOperator};
use keela_syntax::{Code, Span};

use super::Checker;
use super::bodies::unwrapped;
use super::messages::{a, as_decimal};
use crate::types::Type;
use crate::units::{Measure, calculated};

impl Checker<'_> {
    pub(super) fn unary(
        &mut self,
        operator: UnaryOperator,
        inner: &Expression,
        span: Span,
    ) -> Type {
        if operator == UnaryOperator::Not {
            return self.check(inner, &Type::Bool);
        }

        // The smallest Int has no positive one that could be negated.
        if let ExpressionKind::Number(digits) = &inner.kind {
            return self.number(&format!("-{digits}"), span);
        }

        match self.value(inner, None) {
            of @ (Type::Int | Type::Decimal | Type::Amount(_)) => of,
            Type::Invalid | Type::Never | Type::Open => Type::Invalid,

            other => {
                self.report(
                    Code::Operands,
                    inner.span,
                    format!("only a number can have a sign, and this is {}", a(&other)),
                    "Remove the `-`",
                );

                Type::Invalid
            }
        }
    }

    pub(super) fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> Type {
        use BinaryOperator as Is;

        match operator {
            Is::Or | Is::And => {
                self.check(left, &Type::Bool);
                self.check(right, &Type::Bool);

                Type::Bool
            }

            Is::To => {
                self.check(left, &Type::Int);
                self.check(right, &Type::Int);

                Type::list(Type::Int)
            }

            Is::Equal | Is::NotEqual => {
                let first = self.value(left, None);
                let second = self.value(right, Some(&first));

                self.compared(&first, &second, right, span);

                Type::Bool
            }

            Is::Less | Is::LessEqual | Is::Greater | Is::GreaterEqual => {
                self.numbers(operator, left, right, "compares");

                Type::Bool
            }

            Is::Add => self.numbers(operator, left, right, "adds"),
            Is::Subtract => self.numbers(operator, left, right, "subtracts"),
            Is::Multiply => self.numbers(operator, left, right, "multiplies"),
            Is::Divide | Is::Remainder => self.numbers(operator, left, right, "divides"),
        }
    }

    pub(super) fn compared(&mut self, first: &Type, second: &Type, right: &Expression, span: Span) {
        let Some(shared) = first.join(second) else {
            let help = match (first, second) {
                (Type::Option(inner), other) if other.fits(inner) => {
                    "Write it as `some(...)`".to_owned()
                }

                (Type::Amount(amount), Type::Int | Type::Decimal) => {
                    with_unit(right, second, *amount)
                }

                _ => "Compare two values of one type".to_owned(),
            };

            return self.report(
                Code::Comparison,
                right.span,
                format!("this is {}, and it is compared with {}", a(second), a(first)),
                help,
            );
        };

        if !self.is_comparable(&shared) {
            let help = match shared {
                Type::Result(_) => "Take the value out first, with `?` or `else`",
                Type::Any => "Check what they are first, with `as`",
                Type::Error => "Compare their `message`",
                _ => "Compare something in them",
            };

            self.report(
                Code::Comparison,
                span,
                format!("two values cannot be compared as {shared}"),
                help,
            );
        }
    }

    /// Checks two numbers of the same kind, or amounts that go together.
    fn numbers(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        verb: &str,
    ) -> Type {
        let first = self.number_in(left, None, verb);

        // One mistake is enough to say about two strings.
        let Some(first) = first else {
            self.value(right, None);

            return Type::Invalid;
        };

        let Some(second) = self.number_in(right, Some(&first), verb) else {
            return Type::Invalid;
        };

        match (&first, &second) {
            // What is not known could be an amount, and then so is the result.
            (Type::Invalid, Type::Amount(_)) | (Type::Amount(_), Type::Invalid) => Type::Invalid,

            (Type::Invalid, _) | (_, Type::Invalid) if operator == BinaryOperator::Multiply => {
                Type::Invalid
            }

            (Type::Invalid, _) if operator == BinaryOperator::Divide => Type::Invalid,

            (Type::Invalid, of) | (of, Type::Invalid) => of.clone(),

            (Type::Amount(_), _) | (_, Type::Amount(_)) => calculated(operator, &first, &second)
                .unwrap_or_else(|| {
                    self.report_amounts(operator, (left, &first), (right, &second), verb);

                    Type::Invalid
                }),

            _ if first == second => first,

            // Rounding the other one would give a wrong result without a word.
            _ => {
                let whole = if first == Type::Int { left } else { right };

                self.report(
                    Code::Operands,
                    whole.span,
                    format!("this {verb} an Int and a Decimal"),
                    as_decimal(whole),
                );

                Type::Decimal
            }
        }
    }

    fn report_amounts(
        &mut self,
        operator: BinaryOperator,
        (left, first): (&Expression, &Type),
        (right, second): (&Expression, &Type),
        verb: &str,
    ) {
        use BinaryOperator as Is;

        let scales = matches!(operator, Is::Multiply | Is::Divide);

        let help = match (first, second) {
            (Type::Amount(Measure::Tokens), Type::Decimal)
            | (Type::Decimal, Type::Amount(Measure::Tokens))
                if scales && (operator == Is::Multiply || *second == Type::Decimal) =>
            {
                "Tokens are counted, so use an Int".to_owned()
            }

            (Type::Amount(a), Type::Amount(b)) if a == b => {
                "Multiply an amount by a number".to_owned()
            }

            (Type::Amount(a), Type::Amount(b)) if a.is_money() && b.is_money() => {
                let (from, to) = (b.usual_unit(), a.usual_unit());

                format!("Change one into the other first, as in `(price / 1.{from} * rate).{to}`")
            }

            (Type::Amount(_), Type::Amount(_)) => "Use two amounts of one kind".to_owned(),
            _ if operator == Is::Divide => "Only an amount can be divided by an amount".to_owned(),

            (Type::Amount(amount), of) => with_unit(right, of, *amount),
            (of, Type::Amount(amount)) => with_unit(left, of, *amount),
            _ => return,
        };

        let span = if matches!(first, Type::Amount(_)) { right.span } else { left.span };

        self.report(
            Code::Operands,
            span,
            format!("this {verb} {} and {}", a(first), a(second)),
            help,
        );
    }

    /// Checks one side of a calculation, and gives nothing when it is no number. A type that is not
    /// known is `Invalid`.
    fn number_in(&mut self, side: &Expression, hint: Option<&Type>, verb: &str) -> Option<Type> {
        let of = self.value(side, hint);

        let help = match (&of, verb) {
            (Type::Int | Type::Decimal | Type::Amount(_), _) => return Some(of),
            (Type::Invalid | Type::Never | Type::Open, _) => return Some(Type::Invalid),

            (Type::Text, "adds") => "Put strings together in one, as in `\"{first}{second}\"`",
            (Type::Text, _) => "Read a number from it with `.int()` or `.decimal()`",
            (Type::List(_), "adds") => "Put lists together with `.concat(...)`",
            (Type::Option(_), _) => "Say what to use when it is missing, with `else`",
            (Type::Result(_), _) => "Pass a failure on with `?`, or handle it with `else`",
            _ => "Use an Int or a Decimal",
        };

        self.report(
            Code::Operands,
            side.span,
            format!("this {verb} numbers, and here is {}", a(&of)),
            help,
        );

        None
    }
}

/// How a plain number gets the unit of what it stands next to.
pub(super) fn with_unit(number: &Expression, of: &Type, amount: Measure) -> String {
    let unit = amount.usual_unit();

    match &unwrapped(number).kind {
        _ if amount == Measure::Tokens && *of == Type::Decimal => {
            "Tokens are counted. Write a whole number of them, as in `1_000.tokens`".to_owned()
        }

        ExpressionKind::Number(digits) => format!("Give it a unit, as in `{digits}.{unit}`"),
        _ => format!("Give it a unit, as in `(...).{unit}`"),
    }
}
