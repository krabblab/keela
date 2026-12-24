//! What can fail or be missing: `?`, `else`, `as`, and `ask`.

use keela_syntax::tree::{self, Body, Expression, ExpressionKind, Fallback, Name};
use keela_syntax::{Code, Span};

use super::Checker;
use super::bodies::{Gives, Role, Want, unwrapped, value_span};
use super::messages::a;
use crate::types::{Kind, Type};

impl Checker<'_> {
    pub(super) fn pass(&mut self, inner: &Expression, span: Span) -> Type {
        let given = match self.value(inner, None) {
            Type::Result(given) => given.as_ref().clone(),
            Type::Invalid | Type::Never | Type::Open => Type::Invalid,

            other => {
                let help = match &other {
                    Type::Option(_) => "Say what to do when it is missing, with `else`",
                    _ => "Remove it",
                };

                let message = format!("`?` passes a failure on, and this is {}", a(&other));

                self.report(Code::Pass, span, message, help);

                return match other {
                    Type::Option(given) => given.as_ref().clone(),
                    other => other,
                };
            }
        };

        let mark = Span::new(span.end.saturating_sub(1), span.end);

        if self.frame.in_parallel() {
            self.report(Code::Pass,
                mark,
                "`?` cannot leave a `parallel for`, whose other rounds still run",
                "Handle the failure with `else`, or end the round with it and look at the list after",
            );

            return given;
        }

        match &self.frame.gives {
            Gives::Declared { of: Type::Result(_) | Type::Invalid, .. } => {}

            Gives::Declared { of: Type::Nothing, name } if name == "main" && self.file == 0 => {}

            Gives::Declared { of, name } => {
                let name = name.clone();
                let of = Type::result(of.clone());

                self.report(
                    Code::Pass,
                    mark,
                    format!("`{name}` does not say that it can fail"),
                    format!("Let it return `{of}`, or handle the failure with `else`"),
                );
            }

            Gives::Found { .. } => self.report(
                Code::Pass,
                mark,
                "`?` cannot pass a failure out of a small function",
                "Use a `for` loop, or handle the failure with `else`",
            ),

            Gives::Nowhere => self.report(
                Code::Pass,
                mark,
                "there is no function here that could pass a failure on",
                "Handle it with `else`",
            ),
        }

        given
    }

    pub(super) fn checked_as(&mut self, inner: &Expression, written: &tree::Type) -> Type {
        let of = self.type_of(written);

        let given = if let ExpressionKind::Ask(agent, prompt) = &unwrapped(inner).kind {
            self.outside_uses.type_answer(written.span);
            self.ask(agent, prompt)
        } else {
            self.value(inner, None)
        };

        let is_ask = matches!(unwrapped(inner).kind, ExpressionKind::Ask(..));

        if !is_ask && !matches!(given, Type::Any | Type::Invalid | Type::Never) {
            let help = match &given {
                Type::Result(_) => "Pass its failure on first: `(...?) as ...`",
                _ => "Remove the `as`",
            };

            self.report(
                Code::Unsuited,
                inner.span,
                format!("`as` finds out what an Any is, and this is {}", a(&given)),
                help,
            );
        } else if !self.is_answerable(&of) {
            self.report(
                Code::Unsuited,
                written.span,
                format!("{} cannot be read from data", a(&of)),
                "Ask for strings, numbers, enums, and records of them",
            );
        }

        Type::result(of)
    }

    pub(super) fn ask(&mut self, agent: &Expression, prompt: &Expression) -> Type {
        self.outside_uses.reach("ask", agent.span);
        self.check(agent, &Type::Block(Kind::Agent));
        self.check(prompt, &Type::Text);

        Type::result(Type::Text)
    }

    pub(super) fn fall_back(
        &mut self,
        inner: &Expression,
        fallback: &Fallback,
        span: Span,
        want: Want<'_>,
    ) -> Type {
        let hint = match want {
            Want::Value(Some(expected)) => Some(Type::option(expected.clone())),
            _ => None,
        };

        let of = self.value(inner, hint.as_ref());

        let given = match &of {
            Type::Result(given) | Type::Option(given) => given.as_ref().clone(),
            Type::Invalid | Type::Never => Type::Invalid,

            other => {
                let end = Span::new(span.start, inner.span.end);

                self.report(
                    Code::Fallback,
                    end,
                    format!("{} is always there, so its `else` never runs", a(other)),
                    "Remove the `else`",
                );

                other.clone()
            }
        };

        match fallback {
            Fallback::Value(value) if is_pointless(value, &of, &given) => {
                self.report(
                    Code::Fallback,
                    value.span,
                    "without a value this is `none` already",
                    "Remove the `else none`",
                );

                of
            }

            Fallback::Value(value) if given == Type::Nothing => {
                let other = self.raw(value, None);

                if other != Type::Nothing && other != Type::Never {
                    self.report(
                        Code::Fallback,
                        value.span,
                        "nothing is returned here, so nothing can take its place",
                        "Write statements between braces after `else`",
                    );
                }

                Type::Nothing
            }

            Fallback::Value(value) => {
                // Nothing is known of the missing value, and the place around it can still say it.
                let expected = match want {
                    Want::Value(Some(expected)) if given.is_unknown() => expected,
                    _ => &given,
                };

                self.check(value, expected).join(&given).unwrap_or(Type::Invalid)
            }

            Fallback::Body(name, body) => self.recover(name.as_ref(), body, &of, given, want),
        }
    }

    /// Checks the statements that run after a failure.
    pub(super) fn recover(
        &mut self,
        name: Option<&Name>,
        body: &Body,
        of: &Type,
        given: Type,
        want: Want<'_>,
    ) -> Type {
        let inner = match want {
            Want::Value(_) if given == Type::Nothing => Want::Nothing,
            Want::Value(_) if !given.is_open() => Want::Value(Some(&given)),
            other => other,
        };

        let other = self.scope(|checker| {
            if let Some(name) = name {
                let error = if let Type::Option(_) = of {
                    checker.report(
                        Code::Fallback,
                        name.span,
                        "a missing value comes without an error",
                        "Remove the name: `else { ... }`",
                    );

                    Type::Invalid
                } else {
                    Type::Error
                };

                checker.name(name, error, Role::Part);
            }

            checker.body(body, inner)
        });

        if inner.is_nothing() {
            return given;
        }

        given.join(&other).unwrap_or_else(|| {
            self.report(
                Code::Mismatch,
                value_span(body),
                format!("this gives {}, and it stands for {}", a(&other), a(&given)),
                "Give a value of the same type",
            );

            Type::Invalid
        })
    }
}

/// Whether `else none` stands after something that is `none` without it.
fn is_pointless(value: &Expression, of: &Type, given: &Type) -> bool {
    let is_none = matches!(unwrapped(value).kind, ExpressionKind::None);

    is_none
        && matches!(of, Type::Option(_))
        && !matches!(given, Type::Option(_) | Type::Open | Type::Invalid | Type::Never)
}
