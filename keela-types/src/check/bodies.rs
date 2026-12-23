//! Functions, statements, and the names in them.

use keela_syntax::{Code, Span};

use keela_syntax::tree::{
    self, Binding, Body, Expression, ExpressionKind, Fallback, For, Name, Statement, StatementKind,
    Target,
};

use super::items::MAKERS;
use super::messages::{a, filled, handling};
use super::{Checker, Known, MAX_TYPE_DEPTH, Meaning};
use crate::types::{Id, Type};

/// A name inside of a function.
#[derive(Debug, Clone)]
pub(super) struct Local {
    pub of: Type,
    pub role: Role,
    pub span: Span,
    /// How many small functions and parallel rounds were around it.
    pub outside: usize,
    /// Whether anything looked at its last value.
    pub used: bool,
    /// When it was last read, by the clock of the checker.
    pub read_at: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Const,
    Var,
    Parameter,
    /// The item of a loop, or a part that a pattern took out.
    Part,
}

/// The function around what is being checked.
#[derive(Debug)]
pub(super) struct Frame {
    pub gives: Gives,
    pub loops: Vec<Loop>,
}

#[derive(Debug)]
pub(super) enum Gives {
    /// A constant or a default. There is no function to leave.
    Nowhere,
    /// The function says what it returns. A failure in `main` ends the program.
    Declared { of: Type, name: String },
    /// A small function gives whatever its body returns, or what is expected of it.
    Found { of: Type, expected: Option<Type> },
}

#[derive(Debug)]
pub(super) struct Loop {
    pub parallel: bool,
    /// Whether a `break` leaves it.
    pub left: bool,
}

/// What a body is for.
#[derive(Debug, Clone, Copy)]
pub(super) enum Want<'t> {
    Nothing,
    /// Its last line, of a certain type if one is known.
    Value(Option<&'t Type>),
}

impl Want<'_> {
    pub fn is_nothing(self) -> bool {
        matches!(self, Self::Nothing)
    }
}

impl Frame {
    pub fn constant() -> Self {
        Self::new(Gives::Nowhere)
    }

    pub fn new(gives: Gives) -> Self {
        Self { gives, loops: Vec::new() }
    }

    pub fn in_parallel(&self) -> bool {
        self.loops.iter().any(|around| around.parallel)
    }
}

/// What to do with a last line that gives nothing.
const LAST: &str = "End these braces with a value";

impl Checker<'_> {
    pub(super) fn function(&mut self, function: &tree::Function, id: Id) {
        let Some(Known::Function(signature)) = self.known(id).cloned() else {
            return;
        };

        let name = &function.name;
        let of = signature.returns.clone();

        if name.text == "main" && self.file == 0 && !of.may_end() {
            let span = function.returns.as_ref().map_or(name.span, |returns| returns.span);

            self.report(
                Code::Declaration,
                span,
                format!("nobody can use what `main` returns, and it says {of}"),
                "Leave it out, or write `Result` when the program can fail",
            );
        }

        self.frame = Frame::new(Gives::Declared { of: of.clone(), name: name.text.clone() });

        let ends = self.scope(|checker| {
            for (slot, of) in function.parameters.iter().zip(&signature.parameters) {
                checker.name(&slot.name, of.clone(), Role::Parameter);
            }

            checker.body(&function.body, Want::Nothing)
        });

        if ends != Type::Never && !of.may_end() {
            self.report(
                Code::NoValue,
                last_brace(&function.body),
                format!("`{}` can end here without returning its {of}", name.text),
                "Add a `return`",
            );
        }
    }

    /// Opens a scope for the names that are declared meanwhile.
    pub(super) fn scope<T>(&mut self, within: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.opened.len();
        let result = within(self);

        while self.opened.len() > start {
            let Some((name, before)) = self.opened.pop() else {
                break;
            };

            let closed = match before {
                Some(before) => self.locals.insert(name.clone(), before),
                None => self.locals.remove(&name),
            };

            if let Some(local) = closed
                && !local.used
                && local.of.can_fail()
            {
                self.report(
                    Code::Ignored,
                    local.span,
                    format!("`{name}` can hold a failure, and nothing looks at it"),
                    handling(&local.of),
                );
            }
        }

        result
    }

    /// Gives a value a name in the innermost scope.
    pub(super) fn name(&mut self, name: &Name, of: Type, role: Role) {
        let text = name.text.as_str();

        if MAKERS.contains(&text) {
            self.report_maker(name);
        }

        let earlier = self
            .locals
            .get(text)
            .map(|local| local.span)
            .or_else(|| self.names[self.file].get(text).map(|(_, span)| *span));

        if let Some(earlier) = earlier {
            let line = self.line(earlier);

            self.report(
                Code::Taken,
                name.span,
                format!("`{text}` is taken already, on line {line}"),
                "Choose another name",
            );
        }

        let of = self.settled(name, of);
        let local =
            Local { of, role, span: name.span, outside: self.outside, used: false, read_at: 0 };
        let before = self.locals.insert(name.text.clone(), local);

        self.opened.push((name.text.clone(), before));
    }

    /// Makes sure that the type of a name is known as a whole.
    pub(super) fn settled(&mut self, name: &Name, of: Type) -> Type {
        if of == Type::Never {
            return Type::Invalid;
        }

        if of.depth() > MAX_TYPE_DEPTH {
            self.report(
                Code::TooMuch,
                name.span,
                format!("the type of `{}` is nested too deeply", name.text),
                "Put the inner values into a record",
            );

            return Type::Invalid;
        }

        if of.is_open() {
            let example = filled(&of);

            self.report(
                Code::Unclear,
                name.span,
                format!("nothing shows the whole type of `{}`", name.text),
                format!("Write it, as in `{}: {example} = ...`", name.text),
            );

            return Type::Invalid;
        }

        of
    }

    /// Checks `name: Type = value` and says what the name stands for.
    pub(super) fn binding(&mut self, binding: &Binding) -> Type {
        let of = match &binding.annotation {
            Some(annotation) => {
                let of = self.type_of(annotation);

                self.check(&binding.value, &of);
                of
            }

            None => self.value(&binding.value, None),
        };

        self.settled(&binding.name, of)
    }

    /// Checks what stands between two braces. It gives `Never` when nothing goes on after it.
    pub(super) fn body(&mut self, body: &Body, want: Want<'_>) -> Type {
        self.scope(|checker| checker.statements(body, want))
    }

    fn statements(&mut self, body: &Body, want: Want<'_>) -> Type {
        let mut leaves = false;
        let last = body.statements.len().checked_sub(1);

        for (index, statement) in body.statements.iter().enumerate() {
            if let (Want::Value(expected), true) = (want, Some(index) == last)
                && let StatementKind::Expression(value) = &statement.kind
            {
                let of = match expected {
                    Some(expected) => self.check_or(value, expected, LAST),
                    None => self.value_or(value, None, LAST),
                };

                if leaves {
                    return Type::Never;
                }

                return of;
            }

            leaves |= self.statement(statement);
        }

        if leaves {
            return Type::Never;
        }

        if let Want::Value(_) = want {
            self.report(
                Code::NoValue,
                last_brace(body),
                "a value is expected from these statements, and the last line gives none",
                "End them with the value, or leave with `return`",
            );

            return Type::Invalid;
        }

        Type::Nothing
    }

    /// Checks a statement and says whether nothing goes on after it.
    fn statement(&mut self, statement: &Statement) -> bool {
        match &statement.kind {
            StatementKind::Const(binding) => {
                let of = self.binding(binding);

                self.name(&binding.name, of, Role::Const);
                false
            }

            StatementKind::Var(binding) => {
                let of = self.binding(binding);

                self.name(&binding.name, of, Role::Var);
                false
            }

            StatementKind::Assign(target, value) => {
                self.assign(target, value);
                false
            }

            StatementKind::Return(value) => {
                self.leave(value.as_ref(), statement.span);
                true
            }

            StatementKind::Break => {
                self.leave_loop(statement.span, "break");
                true
            }

            StatementKind::Continue => {
                if self.frame.loops.is_empty() {
                    self.report_no_loop(statement.span, "continue");
                }

                true
            }

            StatementKind::While(condition, body) => {
                // Each round reads the condition again.
                let start = self.clock;

                self.check(condition, &Type::Bool);

                let left = self.repeat(false, start, |checker| {
                    checker.body(body, Want::Nothing);
                });

                let forever = matches!(unwrapped(condition).kind, ExpressionKind::Bool(true));

                forever && !left.1
            }

            StatementKind::Expression(expression) => self.unused(expression) == Type::Never,
        }
    }

    fn assign(&mut self, target: &Target, value: &Expression) {
        let Target::Path(path) = target else {
            self.raw(value, None);
            return;
        };

        let Some((name, fields)) = path.split_first() else {
            return;
        };

        let of = self.changed(name);

        let of = fields.iter().fold(of, |of, field| self.field_of(&of, field));

        let read_at = self.locals.get(&name.text).map_or(0, |local| local.read_at);

        self.check(value, &of);

        if fields.is_empty()
            && of.can_fail()
            && let Some(local) = self.locals.get_mut(&name.text)
        {
            local.used = false;

            // Reading the old value to make the new one looks at neither.
            local.read_at = read_at;

            if !self.frame.loops.is_empty() {
                self.rewritten.push(name.text.clone());
            }
        }
    }

    /// The type of a variable that is given a new value.
    fn changed(&mut self, name: &Name) -> Type {
        let text = &name.text;

        let Some(local) = self.locals.get(text) else {
            if self.names[self.file].contains_key(text.as_str()) {
                self.report(
                    Code::Fixed,
                    name.span,
                    format!("`{text}` never changes, because it stands at the top of a file"),
                    "Copy it into a variable first, as in `var changed = ...`",
                );
            } else {
                self.report_unknown(text, name.span, "Declare it first, as in `var {} = ...`");
            }

            return Type::Invalid;
        };

        let (of, role, outside) = (local.of.clone(), local.role, local.outside);

        match role {
            Role::Var if outside < self.outside => self.report(
                Code::Fixed,
                name.span,
                format!("`{text}` cannot change inside of a small function or a `parallel for`"),
                "Give back a value, and collect the values outside",
            ),

            Role::Var => {}

            Role::Const => {
                self.report(
                    Code::Fixed,
                    name.span,
                    format!("`{text}` never changes"),
                    "Declare it with `var` instead of `const`",
                );
            }

            Role::Parameter | Role::Part => self.report(
                Code::Fixed,
                name.span,
                format!("`{text}` was given from outside and never changes"),
                format!("Copy it into a variable first, as in `var changed = {text}`"),
            ),
        }

        of
    }

    fn leave(&mut self, value: Option<&Expression>, span: Span) {
        if self.frame.in_parallel() {
            self.report(
                Code::Leave,
                span,
                "`return` cannot leave a `parallel for`, whose other rounds still run",
                "End the round with a value, and return after the loop",
            );

            if let Some(value) = value {
                self.value(value, None);
            }

            return;
        }

        let expected = match &self.frame.gives {
            Gives::Nowhere => {
                return self.report(
                    Code::Leave,
                    span,
                    "there is no function to return from",
                    "Give the value as the last line",
                );
            }

            Gives::Declared { of, .. } => Some(of.clone()),
            Gives::Found { expected, .. } => expected.clone(),
        };

        let Some(value) = value else {
            if !expected.as_ref().is_some_and(Type::may_end) {
                let what = expected.map_or("a value".to_owned(), |of| format!("a value: {of}"));

                self.report(
                    Code::NoValue,
                    span,
                    format!("this function returns {what}"),
                    "Write it after `return`",
                );
            }

            return;
        };

        if expected == Some(Type::Nothing) {
            let of = self.value(value, None);

            let name = match &self.frame.gives {
                Gives::Declared { name, .. } => name.clone(),
                _ => String::new(),
            };

            if of == Type::Invalid {
                return;
            }

            // What `main` returns could go nowhere.
            let help = if name == "main" && self.file == 0 && of.can_fail() {
                format!("Leave out `return`. {}", handling(&of))
            } else if name == "main" && self.file == 0 {
                "Remove the value, or show it with `print(...)`".to_owned()
            } else {
                format!("Write its type, as in `fn {name}(...) -> {}`", filled(&of))
            };

            let message = format!("`{name}` does not say that it returns something");

            return self.report(Code::Declaration, value.span, message, help);
        }

        let of = match &expected {
            Some(expected) => self.check(value, expected),
            None => self.value(value, None),
        };

        self.gives(of, value.span);
    }

    /// Joins what a small function returns in several places.
    pub(super) fn gives(&mut self, value: Type, span: Span) {
        let Gives::Found { of, .. } = &mut self.frame.gives else {
            return;
        };

        match of.join(&value) {
            Some(joined) => *of = joined,

            None => {
                let message = format!("this returns {}, and an earlier line {of}", a(&value));

                self.report(Code::Mismatch, span, message, "Return the same type everywhere");
            }
        }
    }

    fn leave_loop(&mut self, span: Span, word: &str) {
        match self.frame.loops.last_mut() {
            None => self.report_no_loop(span, word),

            Some(around) if around.parallel => self.report(
                Code::Leave,
                span,
                "`break` cannot leave a `parallel for`, whose other rounds still run",
                "Leave out `parallel`, or end this round with `continue`",
            ),

            Some(around) => around.left = true,
        }
    }

    fn report_no_loop(&mut self, span: Span, word: &str) {
        self.report(
            Code::Leave,
            span,
            format!("`{word}` stands only in a loop"),
            "Leave a function with `return`",
        );
    }

    /// Checks the body of a loop, and says whether a `break` leaves it. The loop began at `start`
    /// on the clock.
    fn repeat<T>(
        &mut self,
        parallel: bool,
        start: usize,
        round: impl FnOnce(&mut Self) -> T,
    ) -> (T, bool) {
        let before = self.rewritten.len();

        self.frame.loops.push(Loop { parallel, left: false });
        self.outside += usize::from(parallel);

        let result = round(self);

        self.outside -= usize::from(parallel);

        // The next round reads what this one wrote at its end.
        for name in &self.rewritten[before..] {
            if let Some(local) = self.locals.get_mut(name)
                && local.read_at > start
            {
                local.used = true;
            }
        }

        let left = self.frame.loops.pop().is_some_and(|around| around.left);

        if self.frame.loops.is_empty() {
            self.rewritten.truncate(before);
        }

        (result, left)
    }

    pub(super) fn each(&mut self, each: &For, want: Want<'_>) -> Type {
        let items = self.value(&each.items, None);

        let item = match &items {
            Type::List(item) => item.as_ref().clone(),
            Type::Invalid | Type::Never => Type::Invalid,

            other => {
                let help = match other {
                    Type::Map(_) => "Go through its `.keys()` or its `.values()`",
                    Type::Text => "Go through its `.lines()` or its `.split(...)`",
                    Type::Int => "Write a range, as in `for number in 1 to 3`",
                    Type::Option(_) | Type::Result(_) => "Say what to do without one: `else []`",
                    _ => "Put it in a list, as in `[...]`",
                };

                self.report(
                    Code::Unsuited,
                    each.items.span,
                    format!("`for` goes through a list, and this is {}", a(other)),
                    help,
                );

                Type::Invalid
            }
        };

        let inner = match want {
            Want::Value(Some(Type::List(inner))) => Want::Value(Some(inner)),
            Want::Value(_) => Want::Value(None),
            Want::Nothing => Want::Nothing,
        };

        let (given, _) = self.repeat(each.parallel, self.clock, |checker| {
            checker.scope(|checker| {
                checker.name(&each.item, item, Role::Part);
                checker.body(&each.body, inner)
            })
        });

        match want {
            Want::Nothing => Type::Nothing,
            // Every round leaves early, so the list stays empty.
            Want::Value(_) if given == Type::Never => Type::list(Type::Open),
            Want::Value(_) => Type::list(given),
        }
    }

    /// Checks an expression that stands alone on its line.
    fn unused(&mut self, expression: &Expression) -> Type {
        let of = match &expression.kind {
            ExpressionKind::Group(inner) => return self.unused(inner),

            ExpressionKind::If(branches, last) => {
                return self.choose(branches, last.as_ref(), expression.span, Want::Nothing);
            }

            ExpressionKind::Match(value, arms) => {
                return self.fit_one(value, arms, Want::Nothing);
            }

            ExpressionKind::For(each) => return self.each(each, Want::Nothing),

            ExpressionKind::Else(inner, fallback @ Fallback::Body(..)) => {
                let of = self.fall_back(inner, fallback, expression.span, Want::Nothing);

                // One failure can be inside of another, or of an option.
                if of.can_fail() {
                    self.report_lost(expression.span, &of);
                }

                // It goes on when nothing failed.
                return Type::Nothing;
            }

            _ => self.raw(expression, None),
        };

        if of.can_fail() {
            self.report_lost(expression.span, &of);
        } else if of != Type::Invalid && !does_something(expression) {
            let help = match &expression.kind {
                ExpressionKind::Binary(tree::BinaryOperator::Equal, ..) => {
                    "One `=` gives a variable a new value"
                }

                ExpressionKind::Name(_) if matches!(of, Type::Function(_)) => {
                    "Call it with parentheses"
                }

                _ => "Give it a name, return it, or remove it",
            };

            self.report(Code::Unused, expression.span, "this value is not used", help);
        }

        of
    }

    fn report_lost(&mut self, span: Span, of: &Type) {
        self.report(
            Code::Ignored,
            span,
            "this can fail, and nothing looks at the failure",
            handling(of),
        );
    }

    pub(super) fn report_unknown(&mut self, name: &str, span: Span, otherwise: &str) {
        let locals = self.locals.keys().map(String::as_str);
        let items = self.names[self.file].keys().copied();

        let help = self
            .suggest(name, locals.chain(items).chain(["print"]).chain(MAKERS))
            .unwrap_or_else(|| otherwise.replace("{}", name));

        self.report(Code::UnknownName, span, format!("there is no `{name}` here"), help);
    }

    /// What a name at the top of this file stands for.
    pub(super) fn meaning(&self, name: &str) -> Option<Meaning> {
        self.names[self.file].get(name).map(|(meaning, _)| *meaning)
    }
}

/// Whether more can happen than a value being made.
fn does_something(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Call(..) | ExpressionKind::Ask(..) | ExpressionKind::Pass(_) => true,
        ExpressionKind::Group(inner) | ExpressionKind::Else(inner, _) => does_something(inner),
        _ => false,
    }
}

/// An expression without the parentheses around it.
pub(super) fn unwrapped(expression: &Expression) -> &Expression {
    let mut inner = expression;

    while let ExpressionKind::Group(deeper) = &inner.kind {
        inner = deeper;
    }

    inner
}

/// The place of the brace that closes a body.
fn last_brace(body: &Body) -> Span {
    Span::new(body.span.end.saturating_sub(1), body.span.end)
}

/// The place of the value that a body gives.
pub(super) fn value_span(body: &Body) -> Span {
    body.statements.last().map_or(body.span, |statement| statement.span)
}
