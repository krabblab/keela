//! Values: what each expression gives, and whether it is what its place expects.

use keela_syntax::tree::{Body, Expression, ExpressionKind, Name, Piece};
use keela_syntax::{Code, Span};

use super::bodies::{Want, value_span};
use super::messages::a;
use super::{Checker, Known, Meaning};
use crate::library::functions_of;
use crate::project::all;
use crate::types::{Id, Type};

/// What to do with a call that returns nothing.
const ALONE: &str = "Put it on a line of its own";

impl Checker<'_> {
    /// Checks an expression against what its place expects, and gives what is known of it then.
    pub(super) fn check(&mut self, expression: &Expression, expected: &Type) -> Type {
        self.check_or(expression, expected, ALONE)
    }

    /// Like [`check`](Self::check), with the help for a call that returns nothing.
    pub(super) fn check_or(
        &mut self,
        expression: &Expression,
        expected: &Type,
        help: &str,
    ) -> Type {
        let of = self.value_or(expression, Some(expected), help);

        if of == Type::Never {
            return of;
        }

        if !of.fits(expected) {
            self.report_misfit(expression, &of, expected);

            // With a part that is not known, the rest could be what is wrong.
            if expected.is_open() {
                return Type::Invalid;
            }

            return expected.clone();
        }

        if expected.is_open() {
            return of.join(expected).unwrap_or(of);
        }

        expected.clone()
    }

    /// Checks an expression whose value is used. What is expected only helps to understand it.
    pub(super) fn value(&mut self, expression: &Expression, expected: Option<&Type>) -> Type {
        self.value_or(expression, expected, ALONE)
    }

    /// Like [`value`](Self::value), with the help for a call that returns nothing.
    pub(super) fn value_or(
        &mut self,
        expression: &Expression,
        expected: Option<&Type>,
        help: &str,
    ) -> Type {
        let of = self.raw(expression, expected);

        if of == Type::Nothing {
            let message = "this returns nothing, and a value is expected";

            self.report(Code::NoValue, expression.span, message, help);

            return Type::Invalid;
        }

        of
    }

    /// Checks any expression, and gives `Nothing` for a call that returns nothing.
    pub(super) fn raw(&mut self, expression: &Expression, expected: Option<&Type>) -> Type {
        let of = self.look(expression, expected);

        self.types.insert(std::ptr::from_ref(expression), of.clone());

        of
    }

    fn look(&mut self, expression: &Expression, expected: Option<&Type>) -> Type {
        let span = expression.span;

        match &expression.kind {
            ExpressionKind::Name(name) => match expected {
                Some(Type::Word(words)) if self.is_free(name) => self.word(*words, name, span),
                _ => self.named(name, span),
            },

            ExpressionKind::TypeName(name) => {
                let of = self.named_type(&Name { text: name.clone(), span });

                if of != Type::Invalid {
                    let help = match of {
                        Type::Enum(..) => format!("Take one of its values, as in `{name}.value`"),
                        _ => format!("Make one, as in `{name} {{ ... }}`"),
                    };

                    self.report(
                        Code::NotAValue,
                        span,
                        format!("`{name}` is a type and not a value"),
                        help,
                    );
                }

                Type::Invalid
            }

            ExpressionKind::Number(digits) => self.number(digits, span),
            ExpressionKind::Bool(_) => Type::Bool,

            ExpressionKind::None => match expected {
                Some(expected @ Type::Option(_)) => expected.clone(),
                _ => Type::option(Type::Open),
            },

            ExpressionKind::Text(pieces) => {
                let mut of = Type::Text;

                for piece in pieces {
                    if let Piece::Value(value) = piece
                        && self.shown_in_text(value) == Type::Secret
                    {
                        of = Type::Secret;
                    }
                }

                of
            }

            ExpressionKind::List(items) => self.list(items, expected),
            ExpressionKind::Map(entries) => self.map(entries, expected),
            ExpressionKind::Record(name, fields) => self.record(name, fields),
            ExpressionKind::Block(block) => self.block(block),
            ExpressionKind::Group(inner) => self.raw(inner, expected),
            ExpressionKind::Field(target, name) => self.member(target, name),

            ExpressionKind::Call(function, arguments) => {
                self.call(function, arguments, expected, span)
            }

            ExpressionKind::Pass(inner) => self.pass(inner, span),
            ExpressionKind::As(inner, of) => self.checked_as(inner, of),
            ExpressionKind::With(inner, fields) => self.with(inner, fields),
            ExpressionKind::Ask(agent, prompt) => self.ask(agent, prompt),
            ExpressionKind::Unary(operator, inner) => self.unary(*operator, inner, span),

            ExpressionKind::Binary(operator, left, right) => {
                self.binary(*operator, left, right, span)
            }

            ExpressionKind::Else(inner, fallback) => {
                self.fall_back(inner, fallback, span, Want::Value(expected))
            }

            ExpressionKind::Lambda(parameters, _) => {
                let name = parameters.first().map_or("it", |name| name.text.as_str());

                self.report(
                    Code::Unclear,
                    span,
                    format!("nothing here says what `{name}` can be"),
                    "Write a function with `fn`, or put this into a call such as `.map(...)`",
                );

                self.skip(expression);

                Type::Invalid
            }

            ExpressionKind::If(branches, last) => {
                self.choose(branches, last.as_ref(), span, Want::Value(expected))
            }

            ExpressionKind::Match(value, arms) => self.fit_one(value, arms, Want::Value(expected)),
            ExpressionKind::For(each) => self.each(each, Want::Value(expected)),
            ExpressionKind::Invalid => Type::Invalid,
        }
    }

    pub(super) fn named(&mut self, name: &str, span: Span) -> Type {
        if let Some(local) = self.locals.get_mut(name) {
            self.clock += 1;
            local.used = true;
            local.read_at = self.clock;

            return local.of.clone();
        }

        match self.meaning(name) {
            Some(Meaning::Item(id)) => {
                self.outside_uses.mention(id, span);
                self.item(id)
            }

            Some(Meaning::Unknown) => Type::Invalid,

            Some(Meaning::File(_)) => {
                self.report(
                    Code::NotAValue,
                    span,
                    format!("`{name}` is a file and not a value"),
                    format!("Take something from it, as in `{name}.other`"),
                );

                Type::Invalid
            }

            None if name == "print" || super::items::MAKERS.contains(&name) => {
                self.report(
                    Code::NotAValue,
                    span,
                    format!("`{name}` is a function of the language, and has to be called here"),
                    format!("Write `{name}(...)`"),
                );

                Type::Invalid
            }

            None if let Some(functions) = functions_of(name) => {
                self.report(
                    Code::NotAValue,
                    span,
                    format!("`{name}` is no value, and only its functions can be used"),
                    format!("It has {}", all(functions.into_iter())),
                );

                Type::Invalid
            }

            None if name == "secret" || name == "optional" => {
                let example = if name == "secret" {
                    "secret(\"API_TOKEN\")"
                } else {
                    "hooks = optional([...])"
                };

                self.report(
                    Code::NotAValue,
                    span,
                    format!("`{name}` is no value without what stands in its parentheses"),
                    format!("Write it as in `{example}`"),
                );

                Type::Invalid
            }

            None => {
                if let Some(words) = self.words_with(name) {
                    self.report_word_alone(words, name, span);
                } else {
                    self.report_unknown(
                        name,
                        span,
                        "Give it a value with `const {} = ...`, or bring it with `use`",
                    );
                }

                Type::Invalid
            }
        }
    }

    /// The type of a constant, a function, or a block.
    pub(super) fn item(&self, id: Id) -> Type {
        match self.known(id) {
            Some(Known::Value(of)) => of.clone(),
            Some(Known::Function(signature)) => Type::Function(signature.clone()),
            Some(Known::Record(_) | Known::Enum(_)) | None => Type::Invalid,
        }
    }

    pub(super) fn number(&mut self, digits: &str, span: Span) -> Type {
        if digits.contains('.') {
            self.fraction(digits, span);

            return Type::Decimal;
        }

        self.whole_number(digits, span);
        Type::Int
    }

    pub(super) fn whole_number(&mut self, digits: &str, span: Span) {
        if digits.parse::<i64>().is_err() {
            self.report(
                Code::NumberRange,
                span,
                format!("an Int goes from {} to {}", i64::MIN, i64::MAX),
                "Write a smaller number, or a Decimal with a dot",
            );
        }
    }

    pub(super) fn fraction(&mut self, digits: &str, span: Span) {
        const MOST: usize = 28;

        let written = digits.trim_start_matches(['-', '0', '.']);

        // Zeros after the dot take a place, although they stand before the first other digit.
        let after_dot = digits.split_once('.').map_or(0, |(_, part)| part.len());

        if written.bytes().filter(u8::is_ascii_digit).count().max(after_dot) > MOST {
            self.report(
                Code::NumberRange,
                span,
                format!("a Decimal has at most {MOST} digits"),
                "Write fewer of them",
            );
        }
    }

    /// A value that becomes part of a text.
    fn shown_in_text(&mut self, value: &Expression) -> Type {
        let of = self.value(value, None);

        if of != Type::Secret {
            self.show(value, &of);
        }

        of
    }

    /// A value that everybody can see.
    pub(super) fn shown(&mut self, value: &Expression) {
        let of = self.value(value, None);

        self.show(value, &of);
    }

    fn show(&mut self, value: &Expression, of: &Type) {
        if is_shown(of) {
            return;
        }

        let help = match of {
            Type::Secret => {
                "Its value is not known here. Only `environment` and `headers` of an `mcp` take it"
            }

            Type::List(inner) if **inner == Type::Text => {
                "Put its items together with `.join(\", \")`"
            }

            Type::List(_) => "Turn its items into strings with `.map(...)`, then use `.join(...)`",
            Type::Option(_) => "Say what to show when it is missing: `else \"nothing\"`",
            Type::Result(_) => "Pass a failure on with `?`, or handle it with `else`",
            Type::Record(..) => "Show one of its fields",
            Type::Function(_) => "Call it with parentheses",
            _ => "Show a String, a number, a Bool, or a value of an enum",
        };

        self.report(Code::Unsuited, value.span, format!("{} cannot stand in a text", a(of)), help);
    }

    pub(super) fn list(&mut self, items: &[Expression], expected: Option<&Type>) -> Type {
        if let Some(Type::List(inner)) = expected.filter(|of| !of.is_open()) {
            for item in items {
                self.check(item, inner);
            }

            return Type::List(inner.clone());
        }

        Type::list(self.alike(items.iter(), "item of this list"))
    }

    pub(super) fn map(
        &mut self,
        entries: &[(Expression, Expression)],
        expected: Option<&Type>,
    ) -> Type {
        let mut seen = std::collections::HashSet::new();

        for (key, _) in entries {
            self.check(key, &Type::Text);

            if let ExpressionKind::Text(pieces) = &key.kind
                && let [Piece::Text(text, _)] = pieces.as_slice()
                && !seen.insert(text.as_str())
            {
                self.report(
                    Code::Fields,
                    key.span,
                    format!("the key {text:?} is there already"),
                    "Remove one",
                );
            }
        }

        let values = entries.iter().map(|(_, value)| value);

        if let Some(Type::Map(inner)) = expected.filter(|of| !of.is_open()) {
            for value in values {
                self.check(value, inner);
            }

            return Type::Map(inner.clone());
        }

        Type::map(self.alike(values, "value of this map"))
    }

    /// The one type that all these values have.
    pub(super) fn alike<'e>(
        &mut self,
        values: impl Iterator<Item = &'e Expression>,
        what: &str,
    ) -> Type {
        let mut shared = Type::Open;

        for value in values {
            let hint = (shared != Type::Open).then(|| shared.clone());
            let of = self.value(value, hint.as_ref());

            match shared.join(&of) {
                Some(joined) => shared = joined,

                None => self.report(
                    Code::Mismatch,
                    value.span,
                    format!("this is {}, and the first {what} is {}", a(&of), a(&shared)),
                    "Give all of them one type",
                ),
            }
        }

        // An item that never comes says nothing about the others.
        if shared == Type::Never { Type::Open } else { shared }
    }

    pub(super) fn choose(
        &mut self,
        branches: &[(Expression, Body)],
        last: Option<&Body>,
        span: Span,
        want: Want<'_>,
    ) -> Type {
        let mut given = Vec::new();

        for (condition, body) in branches {
            self.check(condition, &Type::Bool);
            given.push((self.body(body, want), value_span(body)));
        }

        match (last, want) {
            (Some(body), _) => given.push((self.body(body, want), value_span(body))),
            (None, Want::Nothing) => return Type::Nothing,

            (None, Want::Value(_)) => {
                self.report(
                    Code::NoValue,
                    span,
                    "this has no value when the condition does not hold",
                    "Add an `else { ... }` that gives one",
                );

                return Type::Invalid;
            }
        }

        self.one_of(given, want)
    }
}

/// Whether a value can become part of a text.
pub(super) fn is_shown(of: &Type) -> bool {
    let known = matches!(
        of,
        Type::Text
            | Type::Int
            | Type::Decimal
            | Type::Amount(_)
            | Type::Bool
            | Type::Word(_)
            | Type::Error
            | Type::Enum(..)
    );

    known || matches!(of, Type::Invalid | Type::Never | Type::Open)
}
