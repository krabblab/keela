//! Values: what each expression gives, and whether it is what its place expects.

use std::rc::Rc;

use keela_syntax::Span;

use keela_syntax::tree::{
    self, BinaryOperator, Block, Body, Expression, ExpressionKind, Fallback, Field, Label, Name,
    Piece, UnaryOperator,
};

use super::bodies::{Gives, Role, Want, a, unwrapped};
use super::calls::{called_like, has_method};
use super::{Checker, Known, Meaning, Record};
use crate::project::all;
use crate::types::{Id, Type};

impl Checker<'_> {
    /// Checks an expression against what its place expects, and gives what is expected.
    pub(super) fn check(&mut self, expression: &Expression, expected: &Type) -> Type {
        let of = self.value(expression, Some(expected));

        if !of.fits(expected) {
            self.report_misfit(expression, &of, expected);
        }

        if of == Type::Never { of } else { expected.clone() }
    }

    /// Checks an expression whose value is used. What is expected only helps to understand it.
    pub(super) fn value(&mut self, expression: &Expression, expected: Option<&Type>) -> Type {
        let of = self.raw(expression, expected);

        if of == Type::Nothing {
            self.report(
                expression.span,
                "this returns nothing, and a value is expected",
                "Put it on a line of its own",
            );

            return Type::Invalid;
        }

        of
    }

    /// Checks any expression, and gives `Nothing` for a call that returns nothing.
    pub(super) fn raw(&mut self, expression: &Expression, expected: Option<&Type>) -> Type {
        let span = expression.span;

        match &expression.kind {
            ExpressionKind::Name(name) => self.named(name, span),

            ExpressionKind::TypeName(name) => {
                let of = self.named_type(&Name { text: name.clone(), span });

                if of != Type::Invalid {
                    let help = match of {
                        Type::Enum(..) => format!("Take one of its values, as in `{name}.value`"),
                        _ => format!("Make one, as in `{name} {{ ... }}`"),
                    };

                    self.report(span, format!("`{name}` is a type and not a value"), help);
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
                for piece in pieces {
                    if let Piece::Value(value) = piece {
                        self.shown(value);
                    }
                }

                Type::Text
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
                    span,
                    format!("nothing here says what `{name}` can be"),
                    "Write a function with `fn`, or put this into a call such as `.map(...)`",
                );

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

    fn report_misfit(&mut self, expression: &Expression, of: &Type, expected: &Type) {
        let inner = unwrapped(expression);

        let help = match (of, expected) {
            (Type::Int, Type::Decimal) => match &inner.kind {
                ExpressionKind::Number(digits) => format!("Write `{digits}.0`"),
                _ => "Turn it into one with `.decimal()`".to_owned(),
            },

            (Type::Decimal, Type::Int) => "Turn it into one with `.round()`".to_owned(),

            (Type::Result(inner), _) if *expected == Type::Any || inner.fits(expected) => {
                "Pass a failure on with `?`, or handle it with `else`".to_owned()
            }

            (Type::Option(inner), _) if inner.fits(expected) => {
                "Say what to use when it is missing, as in `... else other`".to_owned()
            }

            (_, Type::Option(inner)) if of.fits(inner) => "Write it as `some(...)`".to_owned(),
            (_, Type::Result(inner)) if of.fits(inner) => "Write it as `ok(...)`".to_owned(),

            (Type::Any, _) => format!("Check it with `as {expected}`"),

            (_, Type::Text) if is_shown(of) => "Put it into a string, as in `\"{...}\"`".to_owned(),
            (Type::Text, Type::Int) => "Read a number from it with `.int()`".to_owned(),
            (Type::Text, Type::Decimal) => "Read a number from it with `.decimal()`".to_owned(),

            (_, Type::Bool) => "Compare it with something, as in `... == ...`".to_owned(),
            (_, Type::List(inner)) if of.fits(inner) => "Put it in a list: `[...]`".to_owned(),
            _ => "Change one of the two".to_owned(),
        };

        let (mut found, mut wanted) = (a(of), a(expected));

        // Two files can each have a type with the same name.
        if found == wanted {
            found += &self.origin(of);
            wanted += &self.origin(expected);
        }

        self.report(expression.span, format!("expected {wanted}, found {found}"), help);
    }

    fn origin(&self, of: &Type) -> String {
        let core = std::iter::successors(Some(of), |of| of.inside()).last();

        match core {
            Some(Type::Record(id, _) | Type::Enum(id, _)) => {
                format!(" of `{}`", self.project.modules[id.file].source.name())
            }

            _ => String::new(),
        }
    }

    fn named(&mut self, name: &str, span: Span) -> Type {
        if let Some(local) = self.locals.get_mut(name) {
            local.used = true;

            return local.of.clone();
        }

        match self.meaning(name) {
            Some(Meaning::Item(id)) => self.item(id),

            Some(Meaning::File(_)) => {
                self.report(
                    span,
                    format!("`{name}` is a file and not a value"),
                    format!("Take something from it, as in `{name}.other`"),
                );

                Type::Invalid
            }

            None if name == "print" || super::items::MAKERS.contains(&name) => {
                self.report(
                    span,
                    format!("`{name}` is a function of the language, and has to be called here"),
                    format!("Write `{name}(...)`"),
                );

                Type::Invalid
            }

            None => {
                self.report_unknown(
                    name,
                    span,
                    "Give it a value with `const {} = ...`, or bring it with `use`",
                );

                Type::Invalid
            }
        }
    }

    /// The type of a constant, a function, or a block.
    fn item(&self, id: Id) -> Type {
        match self.known(id) {
            Some(Known::Value(of)) => of.clone(),
            Some(Known::Function(signature)) => Type::Function(signature.clone()),
            Some(Known::Record(_) | Known::Enum(_)) | None => Type::Invalid,
        }
    }

    fn number(&mut self, digits: &str, span: Span) -> Type {
        if digits.contains('.') {
            return Type::Decimal;
        }

        self.whole_number(digits, span);
        Type::Int
    }

    pub(super) fn whole_number(&mut self, digits: &str, span: Span) {
        if digits.parse::<i64>().is_err() {
            self.report(
                span,
                format!("an Int goes from {} to {}", i64::MIN, i64::MAX),
                "Write a smaller number, or a Decimal with a dot",
            );
        }
    }

    /// A value that becomes part of a text.
    pub(super) fn shown(&mut self, value: &Expression) {
        let of = self.value(value, None);

        if is_shown(&of) {
            return;
        }

        let help = match &of {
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

        self.report(value.span, format!("{} cannot stand in a text", a(&of)), help);
    }

    fn list(&mut self, items: &[Expression], expected: Option<&Type>) -> Type {
        if let Some(Type::List(inner)) = expected {
            for item in items {
                self.check(item, inner);
            }

            return Type::List(inner.clone());
        }

        Type::list(self.alike(items.iter(), "item of this list"))
    }

    fn map(&mut self, entries: &[(Expression, Expression)], expected: Option<&Type>) -> Type {
        let mut seen = std::collections::HashSet::new();

        for (key, _) in entries {
            self.check(key, &Type::Text);

            if let ExpressionKind::Text(pieces) = &key.kind
                && let [Piece::Text(text, _)] = pieces.as_slice()
                && !seen.insert(text.as_str())
            {
                self.report(key.span, format!("the key {text:?} is there already"), "Remove one");
            }
        }

        let values = entries.iter().map(|(_, value)| value);

        if let Some(Type::Map(inner)) = expected {
            for value in values {
                self.check(value, inner);
            }

            return Type::Map(inner.clone());
        }

        Type::map(self.alike(values, "value of this map"))
    }

    /// The one type that all these values have.
    fn alike<'e>(&mut self, values: impl Iterator<Item = &'e Expression>, what: &str) -> Type {
        let mut shared = Type::Open;

        for value in values {
            let hint = (shared != Type::Open).then(|| shared.clone());
            let of = self.value(value, hint.as_ref());

            match shared.join(&of) {
                Some(joined) => shared = joined,

                None => self.report(
                    value.span,
                    format!("this is {}, and the first {what} is {}", a(&of), a(&shared)),
                    "Give all of them one type",
                ),
            }
        }

        // An item that never comes says nothing about the others.
        if shared == Type::Never { Type::Open } else { shared }
    }

    fn record(&mut self, name: &Name, fields: &[Field]) -> Type {
        let of = self.named_type(name);

        let Some(record) = self.fields_of(&of) else {
            if of != Type::Invalid {
                self.report(
                    name.span,
                    format!("`{}` is an enum, so it has no fields", name.text),
                    format!("Take one of its values, as in `{}.value`", name.text),
                );
            }

            self.look_into(fields);

            return Type::Invalid;
        };

        let given = self.set_fields(&record, &of, fields);

        let missing: Vec<_> = record
            .fields
            .iter()
            .enumerate()
            .filter(|(index, field)| !field.has_default && !given.contains(index))
            .map(|(_, field)| field.name.as_str())
            .collect();

        if let Some(first) = missing.first() {
            let help = format!("Add it, as in `{first} = ...`, or give it a default in the record");

            self.report(
                name.span,
                format!("this `{}` has no {}", name.text, all(missing.iter().copied())),
                help,
            );
        }

        of
    }

    fn fields_of(&self, of: &Type) -> Option<Rc<Record>> {
        let Type::Record(id, _) = of else {
            return None;
        };

        match self.known(*id) {
            Some(Known::Record(record)) => Some(record.clone()),
            _ => None,
        }
    }

    /// Checks the values that are given to fields, and says which fields they are.
    fn set_fields(
        &mut self,
        record: &Record,
        of: &Type,
        fields: &[Field],
    ) -> std::collections::HashSet<usize> {
        let mut given = std::collections::HashSet::new();

        for field in fields {
            let (name, value) = match field {
                Field::Value(name, value) => (name, value),

                Field::Block(block) => {
                    self.report(
                        block.kind.span,
                        format!("a record has no blocks, and `{}` begins one", block.kind.text),
                        format!("Write `{} = ...`", block.kind.text),
                    );

                    continue;
                }
            };

            let Some(&index) = record.by_name.get(&name.text) else {
                self.report_no_field(of, record, name);
                self.value(value, None);
                continue;
            };

            if !given.insert(index) {
                self.report(
                    name.span,
                    format!("`{}` has a value already", name.text),
                    "Remove one of them",
                );
            }

            self.check(value, &record.fields[index].of);
        }

        given
    }

    fn report_no_field(&mut self, of: &Type, record: &Record, name: &Name) {
        let names = record.fields.iter().map(|field| field.name.as_str());

        let help = self.suggest(&name.text, names.clone()).unwrap_or_else(|| {
            if record.fields.is_empty() {
                "It has no fields".to_owned()
            } else {
                format!("It has {}", all(names))
            }
        });

        self.report(name.span, format!("{} has no field `{}`", a(of), name.text), help);
    }

    /// Checks values whose place could not be understood, for the mistakes inside of them.
    fn look_into(&mut self, fields: &[Field]) {
        for field in fields {
            if let Field::Value(_, value) = field {
                self.value(value, None);
            }
        }
    }

    /// A block that is a value. What stands in it is not checked yet.
    fn block(&mut self, block: &Block) -> Type {
        if let Some(Label::Text(text)) = &block.label {
            self.check(text, &Type::Text);
        }

        self.kind(&block.kind)
    }

    fn member(&mut self, target: &Expression, name: &Name) -> Type {
        match &target.kind {
            ExpressionKind::TypeName(text) => {
                let of = self.named_type(&Name { text: text.clone(), span: target.span });

                if let Some(choices) = self.choices(&of) {
                    self.choice(&choices, &of, name);
                } else if of != Type::Invalid {
                    self.report(
                        target.span,
                        format!("`{text}` is a type, and only a value of it has fields"),
                        format!("Make one first, as in `{text} {{ ... }}`"),
                    );

                    return Type::Invalid;
                }

                of
            }

            ExpressionKind::Name(text) if self.file_named(text).is_some() => {
                let id = self.file_named(text).and_then(|file| self.exported(file, name));

                id.map_or(Type::Invalid, |id| self.item(id))
            }

            _ => {
                let of = self.value(target, None);

                self.field_of(&of, name)
            }
        }
    }

    /// The file that a name stands for, if it is one.
    pub(super) fn file_named(&self, name: &str) -> Option<usize> {
        match self.meaning(name) {
            Some(Meaning::File(file)) if !self.locals.contains_key(name) => Some(file),
            _ => None,
        }
    }

    pub(super) fn field_of(&mut self, of: &Type, name: &Name) -> Type {
        if let Some(record) = self.fields_of(of) {
            return match record.by_name.get(&name.text) {
                Some(index) => record.fields[*index].of.clone(),

                None => {
                    self.report_no_field(of, &record, name);
                    Type::Invalid
                }
            };
        }

        let help = match of {
            Type::Invalid | Type::Never | Type::Open => return Type::Invalid,
            Type::Error if matches!(name.text.as_str(), "message" | "place") => return Type::Text,

            Type::Error => "It has `message` and `place`".to_owned(),
            Type::Any => "Check what it is first, with `as`".to_owned(),
            Type::Option(_) => "It can be missing. Say what to do then, with `else`".to_owned(),
            Type::Result(_) => "It can be a failure. Pass it on with `?` first".to_owned(),

            _ if has_method(of, &name.text) => {
                format!("Call it with parentheses: `{}`", called_like(of, &name.text))
            }

            _ => self.methods_help(of, &name.text),
        };

        self.report(name.span, format!("{} has no field `{}`", a(of), name.text), help);

        Type::Invalid
    }

    fn pass(&mut self, inner: &Expression, span: Span) -> Type {
        let given = match self.value(inner, None) {
            Type::Result(given) => given.as_ref().clone(),
            Type::Invalid | Type::Never => Type::Invalid,

            other => {
                let help = match &other {
                    Type::Option(_) => "Say what to do when it is missing, with `else`",
                    _ => "Remove it",
                };

                let message = format!("`?` passes a failure on, and this is {}", a(&other));

                self.report(span, message, help);

                return match other {
                    Type::Option(given) => given.as_ref().clone(),
                    other => other,
                };
            }
        };

        let mark = Span::new(span.end.saturating_sub(1), span.end);

        match &self.frame.gives {
            Gives::Declared { of: Type::Result(_) | Type::Invalid, .. } => {}

            Gives::Declared { of: Type::Nothing, name } if name == "main" && self.file == 0 => {}

            Gives::Declared { of, name } => {
                let name = name.clone();
                let of = Type::result(of.clone());

                self.report(
                    mark,
                    format!("`{name}` does not say that it can fail"),
                    format!("Let it return `{of}`, or handle the failure with `else`"),
                );
            }

            Gives::Found { .. } => self.report(
                mark,
                "`?` cannot pass a failure out of a small function",
                "Use a `for` loop, or handle the failure with `else`",
            ),

            Gives::Nowhere => self.report(
                mark,
                "there is no function here that could pass a failure on",
                "Handle it with `else`",
            ),
        }

        given
    }

    fn checked_as(&mut self, inner: &Expression, written: &tree::Type) -> Type {
        let of = self.type_of(written);

        let given = if let ExpressionKind::Ask(agent, prompt) = &unwrapped(inner).kind {
            self.ask(agent, prompt)
        } else {
            self.value(inner, None)
        };

        let is_ask = matches!(unwrapped(inner).kind, ExpressionKind::Ask(..));

        if !is_ask && !matches!(given, Type::Any | Type::Invalid | Type::Never) {
            let help = match &given {
                Type::Result(_) => "Pass its failure on first: `(...?) as ...`",
                Type::Text => "Read what is in it first",
                _ => "Remove the `as`",
            };

            self.report(
                inner.span,
                format!("`as` finds out what an Any is, and this is {}", a(&given)),
                help,
            );
        } else if !self.is_answerable(&of) {
            self.report(
                written.span,
                format!("{} cannot be read from data", a(&of)),
                "Ask for strings, numbers, enums, and records of them",
            );
        }

        Type::result(of)
    }

    fn ask(&mut self, agent: &Expression, prompt: &Expression) -> Type {
        self.check(agent, &Type::Block(crate::types::Kind::Agent));
        self.check(prompt, &Type::Text);

        Type::result(Type::Text)
    }

    fn with(&mut self, inner: &Expression, fields: &[Field]) -> Type {
        let of = self.value(inner, None);

        if let Some(record) = self.fields_of(&of) {
            self.set_fields(&record, &of, fields);

            return of;
        }

        // The fields of a block are not checked yet.
        if !matches!(of, Type::Block(_) | Type::Invalid | Type::Never) {
            self.report(
                inner.span,
                format!("`with` changes fields, and {} has none", a(&of)),
                "Use it with a record or an agent",
            );

            self.look_into(fields);
        }

        of
    }

    fn unary(&mut self, operator: UnaryOperator, inner: &Expression, span: Span) -> Type {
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
                    inner.span,
                    format!("only a number can have a sign, and this is {}", a(&other)),
                    "Remove the `-`",
                );

                Type::Invalid
            }
        }
    }

    fn binary(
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

    fn compared(&mut self, first: &Type, second: &Type, right: &Expression, span: Span) {
        let Some(shared) = first.join(second) else {
            let help = match (first, second) {
                (Type::Option(inner), other) if other.fits(inner) => "Write it as `some(...)`",
                _ => "Compare two values of one type",
            };

            return self.report(
                right.span,
                format!("this is {}, and what it is compared with {}", a(second), a(first)),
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

            self.report(span, format!("two values cannot be compared as {shared}"), help);
        }
    }

    /// Checks two numbers of the same kind.
    fn numbers(&mut self, left: &Expression, right: &Expression, verb: &str) -> Type {
        let first = self.value(left, None);
        let is_number = |of: &Type| matches!(of, Type::Int | Type::Decimal);

        if matches!(first, Type::Invalid | Type::Never | Type::Open) {
            let second = self.value(right, None);

            if !is_number(&second) {
                return Type::Invalid;
            }

            return second;
        }

        if !is_number(&first) {
            let help = match (&first, verb) {
                (Type::Text, "adds") => "Put strings together in one, as in `\"{first}{second}\"`",
                (Type::List(_), "adds") => "Put lists together with `.concat(...)`",
                (Type::Option(_), _) => "Say what to use when it is missing, with `else`",
                (Type::Result(_), _) => "Pass a failure on with `?`, or handle it with `else`",
                _ => "Use an Int or a Decimal",
            };

            self.report(left.span, format!("this {verb} numbers, and here is {}", a(&first)), help);
            self.value(right, None);

            return Type::Invalid;
        }

        self.check(right, &first);
        first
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
                    end,
                    format!("{} is always there, so its `else` never runs", a(other)),
                    "Remove the `else`",
                );

                other.clone()
            }
        };

        match fallback {
            Fallback::Value(value) if given == Type::Nothing => {
                let other = self.raw(value, None);

                if other != Type::Nothing && other != Type::Never {
                    self.report(
                        value.span,
                        "nothing is returned here, so nothing can take its place",
                        "Write statements between braces after `else`",
                    );
                }

                Type::Nothing
            }

            Fallback::Value(value) => {
                let other = self.instead(value, &given, want);

                given.join(&other).unwrap_or(given)
            }

            Fallback::Body(name, body) => self.recover(name.as_ref(), body, &of, given, want),
        }
    }

    /// Checks the value that takes the place of a missing one.
    fn instead(&mut self, value: &Expression, given: &Type, want: Want<'_>) -> Type {
        match want {
            _ if !given.is_open() && *given != Type::Invalid => self.check(value, given),
            Want::Value(expected) => self.value(value, expected),
            Want::Nothing => self.value(value, None),
        }
    }

    /// Checks the statements that run after a failure.
    fn recover(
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

        given.join(&other).unwrap_or(given)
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
fn is_shown(of: &Type) -> bool {
    let known = matches!(
        of,
        Type::Text | Type::Int | Type::Decimal | Type::Bool | Type::Error | Type::Enum(..)
    );

    known || matches!(of, Type::Invalid | Type::Never | Type::Open)
}

fn value_span(body: &Body) -> Span {
    body.statements.last().map_or(body.span, |statement| statement.span)
}
