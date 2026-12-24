//! Calls: of functions, of what every value can do, and of small functions given to them.

use keela_syntax::tree::{Expression, ExpressionKind, LambdaBody, Name};
use keela_syntax::{Code, Span};

use super::Checker;
use super::bodies::{Frame, Gives, Role, Want, unwrapped};
use super::messages::{a, samples, small_function};
use crate::library::{function_of, functions_of};
use crate::project::all;
use crate::types::{Signature, Type};
use crate::units::Unit;

/// What a value can do.
enum Method {
    /// Takes values and gives one.
    Plain(Vec<Type>, Type),
    /// Takes a small function that says yes or no to each item.
    Test(Type),
    Map,
    Fold,
}

const OF_TEXT: &[&str] = &[
    "length",
    "contains",
    "starts_with",
    "ends_with",
    "split",
    "lines",
    "trim",
    "replace",
    "lower",
    "upper",
    "int",
    "decimal",
];

const OF_LIST: &[&str] = &[
    "length", "get", "first", "last", "contains", "add", "concat", "reverse", "join", "filter",
    "find", "any", "all", "map", "fold",
];

const OF_MAP: &[&str] = &["length", "get", "has", "set", "remove", "keys", "values"];

fn names_of(of: &Type) -> &'static [&'static str] {
    match of {
        Type::Text => OF_TEXT,
        Type::Int => &["decimal"],
        Type::Decimal => &["round"],
        Type::List(_) => OF_LIST,
        Type::Map(_) => OF_MAP,
        _ => &[],
    }
}

fn method(of: &Type, name: &str) -> Option<Method> {
    use Method::Plain;

    let text = || Type::Text;
    let item = || of.inside().cloned().unwrap_or(Type::Invalid);

    Some(match (of, name) {
        (Type::Text | Type::List(_) | Type::Map(_), "length") => Plain(vec![], Type::Int),

        (Type::Text, "contains" | "starts_with" | "ends_with") => Plain(vec![text()], Type::Bool),
        (Type::Text, "split") => Plain(vec![text()], Type::list(text())),
        (Type::Text, "lines") => Plain(vec![], Type::list(text())),
        (Type::Text, "trim" | "lower" | "upper") => Plain(vec![], text()),
        (Type::Text, "replace") => Plain(vec![text(), text()], text()),
        (Type::Text, "int") => Plain(vec![], Type::option(Type::Int)),
        (Type::Text, "decimal") => Plain(vec![], Type::option(Type::Decimal)),

        (Type::Int, "decimal") => Plain(vec![], Type::Decimal),
        (Type::Decimal, "round") => Plain(vec![], Type::Int),

        (Type::List(_), "get") => Plain(vec![Type::Int], Type::option(item())),
        (Type::List(_), "first" | "last") => Plain(vec![], Type::option(item())),
        (Type::List(_), "contains") => Plain(vec![item()], Type::Bool),
        (Type::List(_), "add") => Plain(vec![item()], of.clone()),
        (Type::List(_), "concat") => Plain(vec![of.clone()], of.clone()),
        (Type::List(_), "reverse") => Plain(vec![], of.clone()),
        (Type::List(_), "join") => Plain(vec![text()], text()),
        (Type::List(_), "filter") => Method::Test(of.clone()),
        (Type::List(_), "find") => Method::Test(Type::option(item())),
        (Type::List(_), "any" | "all") => Method::Test(Type::Bool),
        (Type::List(_), "map") => Method::Map,
        (Type::List(_), "fold") => Method::Fold,

        (Type::Map(_), "get") => Plain(vec![text()], Type::option(item())),
        (Type::Map(_), "has") => Plain(vec![text()], Type::Bool),
        (Type::Map(_), "set") => Plain(vec![text(), item()], of.clone()),
        (Type::Map(_), "remove") => Plain(vec![text()], of.clone()),
        (Type::Map(_), "keys") => Plain(vec![], Type::list(text())),
        (Type::Map(_), "values") => Plain(vec![], Type::list(item())),

        _ => return None,
    })
}

pub(super) fn has_method(of: &Type, name: &str) -> bool {
    method(of, name).is_some()
}

/// How a call looks, with or without something between its parentheses.
pub(super) fn called_like(of: &Type, name: &str) -> String {
    match method(of, name) {
        Some(Method::Plain(parameters, _)) if parameters.is_empty() => format!(".{name}()"),
        _ => format!(".{name}(...)"),
    }
}

impl Checker<'_> {
    pub(super) fn methods_help(&self, of: &Type, wrong: &str) -> String {
        let names = names_of(of).iter().copied();

        // What other languages call the same things.
        let familiar = match wrong {
            "len" | "size" | "count" => "length",
            "push" | "append" => "add",
            "reduce" => "fold",
            "includes" | "has" => "contains",
            "strip" => "trim",
            "to_int" | "parse_int" => "int",
            "lowercase" | "to_lower" => "lower",
            "uppercase" | "to_upper" => "upper",
            "contains" | "contains_key" => "has",
            _ => "",
        };

        if names.clone().any(|name| name == familiar) {
            return format!("Write `{}`", called_like(of, familiar));
        }

        self.suggest(wrong, names.clone()).unwrap_or_else(|| {
            if names.len() == 0 {
                "It has none".to_owned()
            } else {
                format!("It has {}", all(names))
            }
        })
    }

    pub(super) fn call(
        &mut self,
        function: &Expression,
        arguments: &[Expression],
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        match &function.kind {
            ExpressionKind::Name(name) if name == "secret" && self.is_free(name) => {
                return self.secret(arguments, span);
            }

            ExpressionKind::Name(name) if name == "optional" && self.is_free(name) => {
                self.report(
                    Code::Unsuited,
                    span,
                    "only the whole value of a field in an agent or another block can be optional",
                    "Write it right after the `=`, as in `hooks = optional([...])`",
                );

                self.look_at(arguments);

                return Type::Invalid;
            }

            ExpressionKind::Name(name) if self.is_of_language(name) => {
                return self.make(name, arguments, expected, span);
            }

            ExpressionKind::Field(target, name) => {
                let is_file = matches!(&target.kind, ExpressionKind::Name(text)
                    if self.file_named(text).is_some());

                if let ExpressionKind::Name(group) = &target.kind
                    && !self.locals.contains_key(group)
                    && self.meaning(group).is_none()
                    && let Some(functions) = functions_of(group)
                {
                    return self.call_library(group, &functions, name, arguments, span);
                }

                if !is_file && !matches!(target.kind, ExpressionKind::TypeName(_)) {
                    let of = self.value(target, None);

                    // A name of the program hides a group of the language behind it.
                    if !has_method(&of, &name.text)
                        && let ExpressionKind::Name(group) = &target.kind
                        && function_of(group, &name.text).is_some()
                        && !matches!(of, Type::Invalid | Type::Never | Type::Open)
                    {
                        self.report_hidden(group, name, &of);
                        self.look_at(arguments);

                        return Type::Invalid;
                    }

                    return self.method(&of, name, arguments, span);
                }
            }

            _ => {}
        }

        if let ExpressionKind::Name(name) = &function.kind
            && !self.locals.contains_key(name)
            && self.meaning(name).is_none()
        {
            // What the same thing is called elsewhere.
            let familiar = match name.as_str() {
                "read" | "read_file" | "open" => Some("files.read"),
                "write" | "write_file" => Some("files.write"),
                "list_dir" | "listdir" | "readdir" => Some("files.list"),
                "remove" | "unlink" => Some("files.remove"),
                "run" | "exec" | "system" | "shell" | "spawn" => Some("commands.run"),
                "fetch" | "curl" | "request" | "download" => Some("http.get"),
                _ => None,
            };

            match familiar {
                Some(known) => self.report(
                    Code::UnknownName,
                    function.span,
                    format!("there is no `{name}` here"),
                    format!("Write `{known}(...)`"),
                ),

                None => self.report_unknown(
                    name,
                    function.span,
                    "Write it, as in `fn {}(...) { ... }`, or bring it with `use`",
                ),
            }

            self.look_at(arguments);

            return Type::Invalid;
        }

        let of = self.value(function, None);

        let signature = match of {
            Type::Function(signature) => signature,

            other => {
                if !matches!(other, Type::Invalid | Type::Never) {
                    self.report(
                        Code::NotAFunction,
                        function.span,
                        format!("only functions can be called, and this is {}", a(&other)),
                        "Remove the parentheses",
                    );
                }

                self.look_at(arguments);

                return Type::Invalid;
            }
        };

        self.arguments(&called(function), arguments, &signature, span);

        signature.returns.clone()
    }

    /// Calls something that reaches outside, such as `files.read(...)`.
    fn call_library(
        &mut self,
        group: &str,
        functions: &[&'static str],
        name: &Name,
        arguments: &[Expression],
        span: Span,
    ) -> Type {
        let Some((whole, signature)) = function_of(group, &name.text) else {
            let help = self
                .suggest(&name.text, functions.iter().copied())
                .unwrap_or_else(|| format!("It has {}", all(functions.iter().copied())));

            self.report(
                Code::NoFunction,
                name.span,
                format!("`{group}` has no function `{}`", name.text),
                help,
            );

            self.look_at(arguments);

            return Type::Invalid;
        };

        self.arguments(whole, arguments, &signature, span);
        self.outside_uses.reach(whole, span);

        signature.returns
    }

    fn report_hidden(&mut self, group: &str, name: &Name, of: &Type) {
        self.report(
            Code::NoFunction,
            name.span,
            format!("`{group}` is {} here, and it hides `{group}.{}`", a(of), name.text),
            format!("Give the value another name than `{group}`"),
        );
    }

    fn is_of_language(&self, name: &str) -> bool {
        let known = name == "print" || super::items::MAKERS.contains(&name);

        known && self.is_free(name)
    }

    /// Whether nothing in the program has this name.
    pub(super) fn is_free(&self, name: &str) -> bool {
        !self.locals.contains_key(name) && self.meaning(name).is_none()
    }

    /// Checks arguments that belong to something unknown, for the mistakes inside of them.
    pub(super) fn look_at(&mut self, arguments: &[Expression]) {
        for argument in arguments {
            // A small function says nothing without the function that takes it.
            if matches!(unwrapped(argument).kind, ExpressionKind::Lambda(..)) {
                self.skip(argument);
            } else {
                self.value(argument, None);
            }
        }
    }

    /// Checks what is given to a function, and gives the type of each value.
    fn arguments(
        &mut self,
        name: &str,
        given: &[Expression],
        takes: &Signature,
        span: Span,
    ) -> Vec<Type> {
        let most = takes.parameters.len();

        if given.len() < takes.needed || given.len() > most {
            let count = if takes.needed == most {
                values(most)
            } else {
                format!("{} to {}", takes.needed, values(most))
            };

            let help = if most == 0 {
                format!("Write `{name}()`")
            } else {
                format!("Write it as in `{name}({})`", samples(&takes.parameters))
            };

            self.report(
                Code::Arguments,
                span,
                format!("`{name}` takes {count}, and this gives {}", given.len()),
                help,
            );
        }

        let pairs = given.iter().zip(&takes.parameters);
        let checked = pairs.map(|(argument, of)| self.check(argument, of)).collect();

        self.look_at(given.get(most..).unwrap_or_default());

        checked
    }

    /// Calls one of the functions that are always there.
    fn make(
        &mut self,
        name: &str,
        arguments: &[Expression],
        expected: Option<&Type>,
        span: Span,
    ) -> Type {
        let [argument] = arguments else {
            let help = match name {
                "ok" if arguments.is_empty() => {
                    "A function that returns only `Result` ends with `return`, or without one"
                }

                "failed" => "Say what went wrong, as in `failed(\"The file is empty\")`",
                _ => "Give it exactly one",
            };

            self.report(
                Code::Arguments,
                span,
                format!("`{name}` takes 1 value, and this gives {}", arguments.len()),
                help,
            );

            self.look_at(arguments);

            return Type::Invalid;
        };

        match (name, expected) {
            ("print", _) => {
                self.shown(argument);
                self.outside_uses.reach("print", span);

                Type::Nothing
            }

            ("failed", expected) => {
                self.check(argument, &Type::Text);

                match expected {
                    Some(expected @ Type::Result(_)) => expected.clone(),
                    _ => Type::result(Type::Open),
                }
            }

            ("some", Some(Type::Option(inner))) if !inner.is_open() => {
                self.check(argument, inner);
                Type::Option(inner.clone())
            }

            ("ok", Some(Type::Result(inner))) if !inner.is_open() && **inner != Type::Nothing => {
                self.check(argument, inner);
                Type::Result(inner.clone())
            }

            ("some", _) => Type::option(self.value(argument, None)),
            _ => Type::result(self.value(argument, None)),
        }
    }

    fn method(&mut self, of: &Type, name: &Name, given: &[Expression], span: Span) -> Type {
        if matches!(of, Type::Invalid | Type::Never | Type::Open) {
            self.look_at(given);

            return Type::Invalid;
        }

        let Some(found) = method(of, &name.text) else {
            self.report_no_method(of, name);
            self.look_at(given);

            return Type::Invalid;
        };

        let item = of.inside().cloned().unwrap_or(Type::Invalid);

        match (found, given) {
            (Method::Plain(parameters, gives), _) => {
                self.check_list_method(of, name);

                let needed = parameters.len();
                let signature = Signature { parameters, needed, returns: Type::Nothing };

                let shown = format!(".{}", name.text);
                let checked = self.arguments(&shown, given, &signature, span);

                // `[]` and `{}` learn what they hold from what is added to them.
                match (item.is_open(), name.text.as_str(), checked.as_slice()) {
                    (true, "add", [added]) if *added != Type::Never => Type::list(added.clone()),
                    (true, "set", [_, set]) if *set != Type::Never => Type::map(set.clone()),
                    (true, "concat", [other]) if *other != Type::Never => other.clone(),
                    _ => gives,
                }
            }

            (Method::Test(gives), [test]) => {
                self.apply(test, &[item], Some(&Type::Bool));
                gives
            }

            (Method::Map, [change]) => Type::list(self.apply(change, &[item], None)),

            (Method::Fold, [start, step]) => {
                let whole = self.value(start, None);

                if whole.is_open() {
                    self.report(
                        Code::Unclear,
                        start.span,
                        "nothing shows the whole type of this start",
                        "Give it a name with its type first, as in `const start: List<Int> = []`",
                    );

                    return Type::Invalid;
                }

                self.apply(step, &[whole.clone(), item], Some(&whole));
                whole
            }

            (found, _) => {
                let (count, example) = match found {
                    Method::Fold => (2, "(0, (sum, item) => sum + item)"),
                    Method::Map => (1, "(item => ...)"),
                    _ => (1, "(item => item == ...)"),
                };

                let name = &name.text;

                self.report(
                    Code::Arguments,
                    span,
                    format!("`{name}` takes {}, and this gives {}", values(count), given.len()),
                    format!("Write it as in `.{name}{example}`"),
                );

                self.look_at(given);
                Type::Invalid
            }
        }
    }

    /// Some of what a list can do depends on what it holds.
    fn check_list_method(&mut self, of: &Type, name: &Name) {
        let Type::List(item) = of else {
            return;
        };

        if name.text == "join" && !item.fits(&Type::Text) {
            self.report(
                Code::Unsuited,
                name.span,
                format!("`join` puts strings together, and this list holds {item}"),
                "Turn the items into strings first, as in `.map(item => \"{item}\")`",
            );
        }

        if name.text == "contains" && !self.is_comparable(item) {
            self.report(
                Code::Comparison,
                name.span,
                format!("two values cannot be compared as {item}"),
                "Look for something in them, with `.any(...)`",
            );
        }
    }

    fn report_no_method(&mut self, of: &Type, name: &Name) {
        let text = &name.text;

        let help = match of {
            Type::Option(_) => "It can be missing. Say what to do then, with `else`".to_owned(),
            Type::Result(_) => "It can be a failure. Pass it on with `?` first".to_owned(),
            Type::Any => "Check what it is first, with `as`".to_owned(),
            Type::Record(..) => format!("Write a function, and call it as `{text}(...)`"),

            Type::Int | Type::Decimal if Unit::named(text).is_some() => {
                format!("Units have no parentheses. Write `.{text}`")
            }

            Type::Amount(amount) => {
                format!("Make it a number first, as in `(... / 1.{})`", amount.usual_unit())
            }

            _ => self.methods_help(of, text),
        };

        self.report(
            Code::NoFunction,
            name.span,
            format!("{} has no function `{text}`", a(of)),
            help,
        );
    }

    /// Checks a function that is given to another one, and says what it returns.
    fn apply(&mut self, given: &Expression, takes: &[Type], expected: Option<&Type>) -> Type {
        let ExpressionKind::Lambda(names, body) = &unwrapped(given).kind else {
            return self.apply_named(given, takes, expected);
        };

        if names.len() != takes.len() {
            self.report(
                Code::Arguments,
                given.span,
                format!("this gets {}, and names {}", values(takes.len()), names.len()),
                format!("Write {}", small_function(takes.len())),
            );

            self.skip(given);

            return expected.cloned().unwrap_or(Type::Invalid);
        }

        let gives = Gives::Found { of: Type::Open, expected: expected.cloned() };
        let around = std::mem::replace(&mut self.frame, Frame::new(gives));

        self.outside += 1;

        let of = self.scope(|checker| {
            for (name, of) in names.iter().zip(takes) {
                checker.name(name, of.clone(), Role::Parameter);
            }

            match body.as_ref() {
                LambdaBody::Value(value) => {
                    let of = match expected {
                        Some(expected) => checker.check(value, expected),
                        None => checker.value_or(value, None, "Use a `for` loop"),
                    };

                    // A `return` inside of the value gives something too.
                    checker.gives(of, value.span);
                }

                LambdaBody::Body(body) => {
                    if checker.body(body, Want::Nothing) != Type::Never {
                        let end = Span::new(body.span.end - 1, body.span.end);

                        checker.report(
                            Code::NoValue,
                            end,
                            "this can end here without returning a value",
                            "Add a `return`, or use a `for` loop when there is none",
                        );

                        return Type::Invalid;
                    }
                }
            }

            match &checker.frame.gives {
                Gives::Found { of, .. } => of.clone(),
                _ => Type::Invalid,
            }
        });

        self.outside -= 1;
        self.frame = around;

        if of == Type::Never { Type::Invalid } else { of }
    }

    fn apply_named(&mut self, given: &Expression, takes: &[Type], expected: Option<&Type>) -> Type {
        let signature = match self.value(given, None) {
            Type::Function(signature) => signature,
            Type::Invalid | Type::Never => return Type::Invalid,

            other => {
                self.report(
                    Code::NotAFunction,
                    given.span,
                    format!("expected a function, found {}", a(&other)),
                    format!("Write one, as in {}", small_function(takes.len())),
                );

                return Type::Invalid;
            }
        };

        let count = takes.len();
        let fits = signature.needed <= count
            && count <= signature.parameters.len()
            && takes.iter().zip(&signature.parameters).all(|(given, takes)| given.fits(takes));

        if !fits {
            self.report(
                Code::Arguments,
                given.span,
                format!(
                    "this function takes ({}), and gets ({})",
                    listed(&signature.parameters),
                    listed(takes)
                ),
                format!("Write a small one around it, as in {}", small_function(takes.len())),
            );
        }

        let returns = signature.returns.clone();

        if let Some(expected) = expected {
            if !returns.fits(expected) {
                self.report(
                    Code::Mismatch,
                    given.span,
                    format!("this function returns {}, and {expected} is expected", a(&returns)),
                    format!("Write a small one around it, as in {}", small_function(takes.len())),
                );
            }
        } else if returns == Type::Nothing {
            self.report(
                Code::NoValue,
                given.span,
                "this function returns nothing, and a value is expected",
                "Use a `for` loop",
            );

            return Type::Invalid;
        }

        returns
    }
}

/// What to call a function in a message.
fn called(function: &Expression) -> String {
    match &unwrapped(function).kind {
        ExpressionKind::Name(name) => name.clone(),

        ExpressionKind::Field(target, name) => match &target.kind {
            ExpressionKind::Name(file) => format!("{file}.{}", name.text),
            _ => name.text.clone(),
        },

        _ => "this".to_owned(),
    }
}

fn values(count: usize) -> String {
    match count {
        0 => "no values".to_owned(),
        1 => "1 value".to_owned(),
        more => format!("{more} values"),
    }
}

fn listed(types: &[Type]) -> String {
    types.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_that_an_error_suggests_is_there() {
        let list = Type::list(Type::Int);
        let map = Type::map(Type::Int);

        for of in [Type::Text, Type::Int, Type::Decimal, list, map] {
            for name in names_of(&of) {
                assert!(method(&of, name).is_some(), "{of} has no {name}");
            }
        }
    }
}
