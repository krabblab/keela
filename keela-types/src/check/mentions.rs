//! Which declarations of a file need which others.

use std::collections::HashMap;

use keela_syntax::tree::{
    Body, Expression, ExpressionKind, Fallback, Field, ItemKind, Label, LambdaBody, Piece, Slot,
    StatementKind,
};

use super::{Checker, item_name};

impl Checker<'_> {
    /// For each declaration, the others that have to be there before it can have a value.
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

        items
            .iter()
            .map(|item| {
                let mut found = Vec::new();

                let mut look = |name: &str| found.extend(own.get(name).copied());

                match &item.kind {
                    ItemKind::Const(binding) => names(&binding.value, &mut look),

                    ItemKind::Function(function) => {
                        in_defaults(&function.parameters, &mut look);
                        in_body(&function.body, &mut look);
                    }

                    ItemKind::Record(record) => in_defaults(&record.fields, &mut look),

                    ItemKind::Block(block) => {
                        if let Some(Label::Text(text)) = &block.label {
                            names(text, &mut look);
                        }
                    }

                    ItemKind::Use(_) | ItemKind::Enum(_) => {}
                }

                found.sort_unstable();
                found.dedup();
                found
            })
            .collect()
    }
}

fn in_defaults(slots: &[Slot], look: &mut impl FnMut(&str)) {
    for default in slots.iter().filter_map(|slot| slot.default.as_ref()) {
        names(default, look);
    }
}

fn in_body(body: &Body, look: &mut impl FnMut(&str)) {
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

fn in_fields(fields: &[Field], look: &mut impl FnMut(&str)) {
    for field in fields {
        if let Field::Value(_, value) = field {
            names(value, look);
        }
    }
}

/// Finds every name in an expression that can stand for a declaration.
fn names(expression: &Expression, look: &mut impl FnMut(&str)) {
    match &expression.kind {
        ExpressionKind::Name(name) => look(name),

        ExpressionKind::TypeName(_)
        | ExpressionKind::Number(_)
        | ExpressionKind::Bool(_)
        | ExpressionKind::None
        | ExpressionKind::Invalid => {}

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
            look(&name.text);
            in_fields(fields, look);
        }

        // The fields of a block may refer to others in a circle, such as agents that call each
        // other.
        ExpressionKind::Block(block) => {
            if let Some(Label::Text(text)) = &block.label {
                names(text, look);
            }
        }

        ExpressionKind::Group(inner)
        | ExpressionKind::Field(inner, _)
        | ExpressionKind::Pass(inner)
        | ExpressionKind::As(inner, _)
        | ExpressionKind::Unary(_, inner) => names(inner, look),

        ExpressionKind::Call(function, arguments) => {
            names(function, look);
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
