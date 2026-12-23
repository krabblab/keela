use super::{Mark, Parser, Result};
use crate::token::{Keyword, Symbol, TokenKind};
use crate::{Code, Diagnostic};

use crate::tree::{
    Body, Expression, ExpressionKind, Fallback, Name, Statement, StatementKind, Target,
};

impl Parser {
    /// Reads the body of a word, after its condition or list.
    pub(super) fn body_after(&mut self, word: usize, head: &Expression) -> Result<Body> {
        let named = matches!(head.kind, ExpressionKind::Else(_, Fallback::Body(Some(_), _)));

        if named && !self.is(Symbol::OpenBrace) {
            return Err(self.expected_with_help(
                "`{`",
                "A name between `else` and `{` is that of the error. Put a fallback that is a value \
                 in parentheses",
            ));
        }

        self.body_of(word)
    }

    /// Reads the body that belongs to the word at a place among the tokens.
    pub(super) fn body_of(&mut self, word: usize) -> Result<Body> {
        self.mark_body(word);
        self.body()
    }

    pub(super) fn mark_body(&mut self, word: usize) {
        self.marks.push((self.tokens[word].span.start, Mark::Word));
        self.mark(Mark::Body);
    }

    pub(super) fn body(&mut self) -> Result<Body> {
        let (statements, span) = self.braced(Self::statement)?;

        Ok(body_of(statements, span))
    }

    pub(super) fn statement(&mut self) -> Result<Statement> {
        let start = self.token().span;

        let kind = match self.token().kind {
            TokenKind::Keyword(Keyword::Const) => {
                self.advance();
                StatementKind::Const(self.binding()?)
            }

            TokenKind::Keyword(Keyword::Var) => {
                self.advance();
                StatementKind::Var(self.binding()?)
            }

            TokenKind::Keyword(Keyword::Return) => {
                self.advance();

                let ends = !self.same_line()
                    || self.is(Symbol::CloseBrace)
                    || self.is(Symbol::Comma)
                    || self.token().kind == TokenKind::End;

                StatementKind::Return(if ends { None } else { Some(self.expression()?) })
            }

            TokenKind::Keyword(Keyword::Break) => {
                self.advance();
                StatementKind::Break
            }

            TokenKind::Keyword(Keyword::Continue) => {
                self.advance();
                StatementKind::Continue
            }

            TokenKind::Keyword(Keyword::While) => {
                let word = self.at;

                self.advance();

                let condition = self.expression()?;

                let body = self.body_after(word, &condition)?;

                StatementKind::While(condition, body)
            }

            TokenKind::Symbol(Symbol::Underscore) => {
                self.advance();
                self.expect(Symbol::Equal)?;
                StatementKind::Assign(Target::Nothing, self.expression()?)
            }

            TokenKind::Name(ref word)
                if word == "let" && matches!(self.token_after(1).kind, TokenKind::Name(_)) =>
            {
                let error = Diagnostic::new(Code::Foreign, start, "`let` has no meaning in Keela");

                return Err(self.report(error.with_help(
                    "Write `const` for a value that never changes, or `var` for one that does",
                )));
            }

            _ => self.expression_or_assignment()?,
        };

        Ok(Statement { kind, span: self.since(start) })
    }

    fn expression_or_assignment(&mut self) -> Result<StatementKind> {
        let left = self.expression()?;

        if !self.same_line() || !self.is(Symbol::Equal) {
            return Ok(StatementKind::Expression(left));
        }

        if matches!(left.kind, ExpressionKind::Text(_)) {
            let error = Diagnostic::new(
                Code::Misplaced,
                left.span,
                "these braces hold statements, not a map",
            );

            return Err(self.report(error.with_help("Put the map in parentheses")));
        }

        let Some(path) = path_of(&left) else {
            let error = Diagnostic::new(
                Code::Misplaced,
                left.span,
                "only a variable or a field of one can change",
            );

            return Err(self.report(error.with_help("Compare two values with `==`")));
        };

        self.advance();

        Ok(StatementKind::Assign(Target::Path(path), self.expression()?))
    }
}

pub(super) fn body_of(statements: Vec<Statement>, span: crate::Span) -> Body {
    let height = statements.iter().map(|statement| statement.kind.height()).max().unwrap_or(0);

    Body { statements, span, height }
}

fn path_of(expression: &Expression) -> Option<Vec<Name>> {
    match &expression.kind {
        ExpressionKind::Name(text) => {
            Some(vec![Name { text: text.clone(), span: expression.span }])
        }

        ExpressionKind::Field(inner, name) => {
            let mut path = path_of(inner)?;

            path.push(name.clone());

            Some(path)
        }

        _ => None,
    }
}
