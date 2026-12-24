//! Turns the statements and expressions of a function into instructions.

mod calls;
mod expressions;
mod failures;
mod loops;
pub(crate) mod parts;
mod patterns;
mod statements;

use std::collections::HashMap;

use keela_syntax::Span;
use keela_types::{Id, Meaning, Type};
use wasm_encoder::{Instruction, ValType};

use crate::function::{Function, Label};
use crate::module::Program;
use crate::operations::Operation;
use crate::representation::held;

/// A value with a name, or one that has none and is needed twice.
#[derive(Debug, Clone)]
pub(crate) struct Variable {
    pub local: u32,
    pub of: Type,
}

/// What `return` does.
#[derive(Debug, Clone)]
pub(crate) enum Leave {
    /// There is nothing to return from.
    Nowhere,
    Function(Type),

    /// A small function is part of the one around it, so its value goes into a local.
    Small {
        result: Variable,
        end: Label,
    },
}

/// What `break` and `continue` do.
#[derive(Debug, Clone, Copy)]
pub(super) enum Loop {
    Here {
        again: Label,
        end: Label,
    },

    /// A round of a parallel loop is a function of its own.
    Round,
}

pub(crate) struct Writer<'w, 'p> {
    pub program: &'w mut Program<'p>,
    pub code: Function,
    file: usize,
    variables: HashMap<&'p str, Variable>,

    /// The names of the open scopes, with what they stood for before, and whether their local is
    /// free after it.
    opened: Vec<(&'p str, Option<Variable>, bool)>,

    leave: Leave,
    loops: Vec<Loop>,
}

impl<'w, 'p> Writer<'w, 'p> {
    pub fn new(program: &'w mut Program<'p>, file: usize, parameters: usize, leave: Leave) -> Self {
        Self {
            program,
            code: Function::new(parameters),
            file,
            variables: HashMap::new(),
            opened: Vec::new(),
            leave,
            loops: Vec::new(),
        }
    }

    pub fn finish(mut self) -> Function {
        self.code.end();

        self.code
    }

    pub fn at(&mut self, span: Span) {
        self.code.at(Some((self.file, span)));
    }

    /// Calls the runtime for a part of the source, which an error in there shows.
    pub fn operate(&mut self, operation: Operation, span: Span) {
        self.call(operation as u32, span);
    }

    fn call(&mut self, function: u32, span: Span) {
        self.at(span);
        self.code.emit(&Instruction::Call(function));
    }

    /// Turns the value that was just made into how its place holds it. Without a place, it goes.
    pub fn turn(&mut self, from: &Type, to: Option<&Type>, span: Span) {
        use ValType::{I32, I64};

        if is_never(from) {
            self.code.emit(&Instruction::Unreachable);

            return;
        }

        let (Some(before), Some(to)) = (held(from), to) else {
            if held(from).is_some() {
                self.code.emit(&Instruction::Drop);
            }

            return;
        };

        match (before, held(to)) {
            (I64, Some(ValType::Ref(_))) => self.operate(Operation::Int, span),

            (I32, Some(ValType::Ref(_))) => {
                if let Type::Enum(id, _) = from {
                    let choices = self.program.choices(*id);

                    self.code.emit(&Instruction::I32Const(choices as i32));
                    self.operate(Operation::Choice, span);
                } else {
                    self.operate(Operation::Bool, span);
                }
            }

            (ValType::Ref(_), Some(I64)) => self.operate(Operation::AsInt, span),
            (ValType::Ref(_), Some(I32)) => self.operate(Operation::AsWord, span),

            _ => {}
        }
    }

    /// Keeps the value that was just made.
    pub(super) fn keep(&mut self, of: Type) -> Variable {
        let local = self.code.local(held(&of).unwrap_or(ValType::EXTERNREF));

        self.code.set(local);

        Variable { local, of }
    }

    pub(super) fn release(&mut self, variable: &Variable) {
        self.code.release(variable.local);
    }

    /// Opens a scope for the names that are declared meanwhile.
    pub(super) fn scope(&mut self, within: impl FnOnce(&mut Self)) {
        let start = self.opened.len();

        within(self);

        for (name, before, is_own) in self.opened.split_off(start).into_iter().rev() {
            let closed = match before {
                Some(before) => self.variables.insert(name, before),
                None => self.variables.remove(name),
            };

            if let (Some(closed), true) = (closed, is_own) {
                self.release(&closed);
            }
        }
    }

    /// Gives a name to something whose local ends together with the scope.
    pub(super) fn name(&mut self, name: &'p str, variable: Variable) {
        let before = self.variables.insert(name, variable);

        self.opened.push((name, before, true));
    }

    /// Gives a name to something that somebody else keeps.
    pub fn name_given(&mut self, name: &'p str, local: u32, of: Type) {
        let before = self.variables.insert(name, Variable { local, of });

        self.opened.push((name, before, false));
    }

    /// The file that a name stands for, if it is one.
    fn file_named(&self, name: &str) -> Option<usize> {
        match self.program.checked.meaning(self.file, name) {
            Some(Meaning::File(file)) if !self.variables.contains_key(name) => Some(file),
            _ => None,
        }
    }

    /// Whether something in the program has a name.
    pub fn is_named(&self, name: &str) -> bool {
        self.variables.contains_key(name) || self.program.checked.meaning(self.file, name).is_some()
    }

    /// Whether a pattern is a word, such as `read` for a tool, and not a new name.
    fn is_word(&self, name: &str, of: &Type) -> bool {
        let Type::Word(words) = of else {
            return false;
        };

        !self.is_named(name) && self.program.checked.project().words(*words).contains(&name)
    }

    pub fn setup_place(&mut self, span: Span) -> u32 {
        self.program.setup_place(self.file, span)
    }

    /// The declaration that a name stands for.
    fn item_named(&self, name: &str) -> Option<Id> {
        match self.program.checked.meaning(self.file, name) {
            Some(Meaning::Item(id)) if !self.variables.contains_key(name) => Some(id),
            _ => None,
        }
    }
}

/// Whether no value of this type can be there, because the program leaves before.
pub(super) fn is_never(of: &Type) -> bool {
    matches!(of, Type::Never | Type::Invalid | Type::Open)
}
