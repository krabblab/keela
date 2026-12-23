//! Which declarations of a file need which others.

use std::collections::HashMap;

use keela_syntax::tree::{
    Body, Expression, ExpressionKind, Fallback, Field, ItemKind, Label, LambdaBody, Piece, Slot,
    StatementKind,
};

use super::{Checker, item_name};

/// Goes through the names of an expression.
struct Look<'l> {
    /// Gets each name, and how many values it is called or made with. Fewer than there are need
    /// the defaults of the others.
    found: &'l mut dyn FnMut(&str, usize),

    /// Whether to go into the blocks that are values. Their fields may refer to others in a
    /// circle, such as agents that call each other.
    blocks: bool,
}

impl Checker<'_> {
    /// For each declaration, what has to be there before it can have a value.
    ///
    /// The defaults of a function or a record are a node of their own, after all declarations.
    /// Only what leaves out a value needs them.
    ///
    /// No local name repeats one from the top of a file, so a name can be looked up without
    /// knowing where it stands.
    pub(super) fn mentions(&self) -> Vec<Vec<usize>> {
        let items = &self.tree().items;

        let own: HashMap<_, _> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| !matches!(item.kind, ItemKind::Use(_) | ItemKind::Block(_)))
            .filter_map(|(index, item)| Some((item_name(&item.kind)?.text.as_str(), index)))
            .collect();

        let needed = |within: &dyn Fn(&mut Look<'_>)| {
            let mut found = Vec::new();

            let mut add = |name: &str, given: usize| {
                let Some(&index) = own.get(name) else {
                    return;
                };

                found.push(index);

                if given < defaults_of(&items[index].kind).len() {
                    found.push(items.len() + index);
                }
            };

            within(&mut Look { found: &mut add, blocks: false });

            found.sort_unstable();
            found.dedup();
            found
        };

        let values = items.iter().map(|item| {
            needed(&|look| match &item.kind {
                ItemKind::Const(binding) => names(&binding.value, look),
                ItemKind::Function(function) => in_body(&function.body, look),

                ItemKind::Block(block) => {
                    if let Some(Label::Text(text)) = &block.label {
                        names(text, look);
                    }
                }

                ItemKind::Record(_) | ItemKind::Use(_) | ItemKind::Enum(_) => {}
            })
        });

        let defaults = items.iter().map(|item| {
            needed(&|look| {
                for default in
                    defaults_of(&item.kind).iter().filter_map(|slot| slot.default.as_ref())
                {
                    names(default, look);
                }
            })
        });

        values.chain(defaults).collect()
    }
}

/// The parameters or fields of a declaration, which can have defaults.
pub(super) fn defaults_of(kind: &ItemKind) -> &[Slot] {
    match kind {
        ItemKind::Function(function) => &function.parameters,
        ItemKind::Record(record) => &record.fields,
        _ => &[],
    }
}

fn in_body(body: &Body, look: &mut Look<'_>) {
    for statement in &body.statements {
        match &statement.kind {
            StatementKind::Const(binding) | StatementKind::Var(binding) => {
                names(&binding.value, look);
            }

            StatementKind::Assign(_, value) | StatementKind::Expression(value) => {
                names(value, look);
            }

            StatementKind::Return(value) => value.iter().for_each(|value| names(value, look)),

            StatementKind::Break | StatementKind::Continue => {}

            StatementKind::While(condition, body) => {
                names(condition, look);
                in_body(body, look);
            }
        }
    }
}

/// Finds every name in an expression, also in the blocks inside of it.
pub(super) fn all_names(expression: &Expression, found: &mut dyn FnMut(&str, usize)) {
    names(expression, &mut Look { found, blocks: true });
}

/// Finds every name that some statements read, also in the blocks inside of them.
pub fn names_in(body: &Body, found: &mut dyn FnMut(&str)) {
    in_body(body, &mut Look { found: &mut |name, _| found(name), blocks: true });
}

/// Finds every name in some fields, also in the blocks inside of them.
pub(super) fn all_names_of(fields: &[Field], found: &mut dyn FnMut(&str, usize)) {
    in_fields(fields, &mut Look { found, blocks: true });
}

fn in_fields(fields: &[Field], look: &mut Look<'_>) {
    for field in fields {
        match field {
            Field::Value(_, value) => names(value, look),
            Field::Block(inner) if look.blocks => in_fields(&inner.fields, look),

            Field::Block(_) => {}
        }
    }
}

/// Finds every name in an expression that can stand for a declaration.
fn names(expression: &Expression, look: &mut Look<'_>) {
    match &expression.kind {
        ExpressionKind::Name(name) => (look.found)(name, 0),

        ExpressionKind::None | ExpressionKind::Invalid => {}

        ExpressionKind::TypeName(_) | ExpressionKind::Number(_) | ExpressionKind::Bool(_) => {}

        ExpressionKind::Text(pieces) => {
            for piece in pieces {
                if let Piece::Value(value) = piece {
                    names(value, look);
                }
            }
        }

        ExpressionKind::List(items) => items.iter().for_each(|item| names(item, look)),

        ExpressionKind::Map(entries) => {
            for (key, value) in entries {
                names(key, look);
                names(value, look);
            }
        }

        // Making a record can use its defaults.
        ExpressionKind::Record(name, fields) => {
            (look.found)(&name.text, fields.len());
            in_fields(fields, look);
        }

        ExpressionKind::Block(block) => {
            if let Some(Label::Text(text)) = &block.label {
                names(text, look);
            }

            if look.blocks {
                in_fields(&block.fields, look);
            }
        }

        ExpressionKind::Group(inner)
        | ExpressionKind::Field(inner, _)
        | ExpressionKind::Pass(inner)
        | ExpressionKind::As(inner, _)
        | ExpressionKind::Unary(_, inner) => names(inner, look),

        ExpressionKind::Call(function, arguments) => {
            match &function.kind {
                ExpressionKind::Name(name) => (look.found)(name, arguments.len()),
                _ => names(function, look),
            }

            arguments.iter().for_each(|argument| names(argument, look));
        }

        ExpressionKind::With(inner, fields) => {
            names(inner, look);
            in_fields(fields, look);
        }

        ExpressionKind::Ask(left, right) | ExpressionKind::Binary(_, left, right) => {
            names(left, look);
            names(right, look);
        }

        ExpressionKind::Else(inner, fallback) => {
            names(inner, look);

            match fallback {
                Fallback::Value(value) => names(value, look),
                Fallback::Body(_, body) => in_body(body, look),
            }
        }

        ExpressionKind::Lambda(_, body) => match body.as_ref() {
            LambdaBody::Value(value) => names(value, look),
            LambdaBody::Body(body) => in_body(body, look),
        },

        ExpressionKind::If(branches, last) => {
            for (condition, body) in branches {
                names(condition, look);
                in_body(body, look);
            }

            last.iter().for_each(|body| in_body(body, look));
        }

        ExpressionKind::Match(value, arms) => {
            names(value, look);
            arms.iter().for_each(|arm| in_body(&arm.body, look));
        }

        ExpressionKind::For(each) => {
            names(&each.items, look);
            in_body(&each.body, look);
        }
    }
}
