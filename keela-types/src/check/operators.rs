//! Calculations and comparisons.

use keela_syntax::tree::{BinaryOperator, Expression, ExpressionKind, UnaryOperator};
use keela_syntax::{Code, Span};

use super::Checker;
use super::messages::{a, as_decimal};
use crate::types::Type;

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
            of @ (Type::Int | Type::Decimal) => of,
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
                self.numbers(left, right, "compares");

                Type::Bool
            }

            Is::Add => self.numbers(left, right, "adds"),
            Is::Subtract => self.numbers(left, right, "subtracts"),
            Is::Multiply => self.numbers(left, right, "multiplies"),
            Is::Divide | Is::Remainder => self.numbers(left, right, "divides"),
        }
    }

    pub(super) fn compared(&mut self, first: &Type, second: &Type, right: &Expression, span: Span) {
        let Some(shared) = first.join(second) else {
            let help = match (first, second) {
                (Type::Option(inner), other) if other.fits(inner) => "Write it as `some(...)`",
                _ => "Compare two values of one type",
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

    /// Checks two numbers of the same kind.
    pub(super) fn numbers(&mut self, left: &Expression, right: &Expression, verb: &str) -> Type {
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
            (Type::Invalid, of) | (of, Type::Invalid) => of.clone(),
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

    /// Checks one side of a calculation, and gives nothing when it is no number. A type that is not
    /// known is `Invalid`.
    fn number_in(&mut self, side: &Expression, hint: Option<&Type>, verb: &str) -> Option<Type> {
        let of = self.value(side, hint);

        let help = match (&of, verb) {
            (Type::Int | Type::Decimal, _) => return Some(of),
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
