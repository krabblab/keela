use super::statements::body_of;
use super::{Failed, MAX_HEIGHT, Parser, Result};
use crate::token::{Keyword, Symbol, TokenKind};

use crate::tree::{
    Arm, BinaryOperator, Expression, ExpressionKind, Fallback, For, LambdaBody, Name, Pattern,
    PatternKind, Piece, UnaryOperator,
};

use crate::{Code, Diagnostic, Span};

/// How tightly `not` holds what follows: looser than a comparison, tighter than `and`.
const NOT: u8 = 3;

/// The operators between two values, with how tightly each one holds them.
fn operator(kind: &TokenKind) -> Option<(BinaryOperator, u8)> {
    use BinaryOperator as Is;

    Some(match kind {
        TokenKind::Keyword(Keyword::Or) => (Is::Or, 1),
        TokenKind::Keyword(Keyword::And) => (Is::And, 2),
        TokenKind::Symbol(Symbol::EqualEqual) => (Is::Equal, COMPARISON),
        TokenKind::Symbol(Symbol::NotEqual) => (Is::NotEqual, COMPARISON),
        TokenKind::Symbol(Symbol::Less) => (Is::Less, COMPARISON),
        TokenKind::Symbol(Symbol::LessEqual) => (Is::LessEqual, COMPARISON),
        TokenKind::Symbol(Symbol::Greater) => (Is::Greater, COMPARISON),
        TokenKind::Symbol(Symbol::GreaterEqual) => (Is::GreaterEqual, COMPARISON),
        TokenKind::Keyword(Keyword::To) => (Is::To, RANGE),
        TokenKind::Symbol(Symbol::Plus) => (Is::Add, 6),
        TokenKind::Symbol(Symbol::Minus) => (Is::Subtract, 6),
        TokenKind::Symbol(Symbol::Star) => (Is::Multiply, 7),
        TokenKind::Symbol(Symbol::Slash) => (Is::Divide, 7),
        TokenKind::Symbol(Symbol::Percent) => (Is::Remainder, 7),
        _ => return None,
    })
}

const COMPARISON: u8 = 4;

const RANGE: u8 = 5;

impl Parser {
    /// Puts an expression together, unless it grew too tall.
    fn expression_of(&mut self, kind: ExpressionKind, start: Span) -> Result<Expression> {
        let span = self.since(start);
        let height = kind.inner_height() + 1;

        if height > MAX_HEIGHT {
            let error = Diagnostic::new(Code::TooMuch, span, "this expression has too many parts");

            return Err(self.report(error.with_help("Give some of them names with `const`")));
        }

        Ok(Expression { kind, span, height })
    }

    pub(super) fn expression(&mut self) -> Result<Expression> {
        let value = self.whole_expression()?;

        self.value_end = self.at;

        Ok(value)
    }

    fn whole_expression(&mut self) -> Result<Expression> {
        self.deeper(|parser| {
            let start = parser.token().span;
            let value = parser.operation(0)?;

            // `else` never begins a statement, so it may stand on the next line.
            if !parser.eat_else() {
                return Ok(value);
            }

            let word = parser.at - 1;
            let named = matches!(parser.token().kind, TokenKind::Name(_)) && parser.brace_follows();

            let fallback = if named {
                let name = parser.name("the name of an error")?;
                Fallback::Body(Some(name), parser.body_of(word)?)
            } else if parser.is(Symbol::OpenBrace) {
                Fallback::Body(None, parser.body_of(word)?)
            } else {
                Fallback::Value(Box::new(parser.expression()?))
            };

            parser.expression_of(ExpressionKind::Else(Box::new(value), fallback), start)
        })
    }

    /// Reads operators that hold at least this tightly.
    fn operation(&mut self, least: u8) -> Result<Expression> {
        let start = self.token().span;

        if least > NOT && self.is_word(Keyword::Not) {
            let error = Diagnostic::new(Code::Order, start, "`not` cannot follow this operator");

            return Err(self.report(error.with_help("Put `not` and its value in parentheses")));
        }

        let mut left = if self.eat_word(Keyword::Not) {
            let inner = self.deeper(|parser| parser.operation(NOT))?;
            self.expression_of(ExpressionKind::Unary(UnaryOperator::Not, Box::new(inner)), start)?
        } else {
            self.sign()?
        };

        while self.same_line()
            && let Some((operator, strength)) = operator(&self.token().kind)
            && strength >= least
        {
            self.advance();

            let right = self.deeper(|parser| parser.operation(strength + 1))?;
            let kind = ExpressionKind::Binary(operator, Box::new(left), Box::new(right));

            left = self.expression_of(kind, start)?;

            if matches!(strength, COMPARISON | RANGE) {
                self.refuse_chain(strength)?;
            }
        }

        Ok(left)
    }

    /// `a < b < c` would compare a truth with a number, which nobody means.
    fn refuse_chain(&mut self, strength: u8) -> Result<()> {
        let again = self.same_line()
            && operator(&self.token().kind).is_some_and(|(_, next)| next == strength);

        if !again {
            return Ok(());
        }

        let written = self.token().kind.describe();
        let error = Diagnostic::new(
            Code::Order,
            self.token().span,
            format!("{written} cannot follow another one"),
        );

        Err(self.report(error.with_help(if strength == COMPARISON {
            "Join two comparisons with `and`"
        } else {
            "A range has one start and one end"
        })))
    }

    fn sign(&mut self) -> Result<Expression> {
        let start = self.token().span;

        if !self.eat(Symbol::Minus) {
            return self.postfix(true);
        }

        let inner = self.deeper(Self::sign)?;

        self.expression_of(ExpressionKind::Unary(UnaryOperator::Minus, Box::new(inner)), start)
    }

    /// Reads a value with what is attached to it. The words of an `ask` leave `?`, `as`, and
    /// `with` to the `ask` itself, because they are about its answer.
    fn postfix(&mut self, whole: bool) -> Result<Expression> {
        let start = self.token().span;
        let mut value = self.primary(whole)?;

        loop {
            // A chain of calls often goes on with a dot on the next line.
            if self.eat(Symbol::Dot) {
                let name = self.field_name()?;
                value = self.expression_of(ExpressionKind::Field(Box::new(value), name), start)?;

                continue;
            }

            if !self.same_line() {
                return Ok(value);
            }

            let kind = if self.eat(Symbol::OpenParen) {
                let arguments = self.separated(Symbol::CloseParen, Self::expression)?;
                ExpressionKind::Call(Box::new(value), arguments)
            } else if whole && self.eat(Symbol::Question) {
                ExpressionKind::Pass(Box::new(value))
            } else if whole && self.eat_word(Keyword::As) {
                ExpressionKind::As(Box::new(value), self.type_of()?)
            } else if whole && self.eat_word(Keyword::With) {
                ExpressionKind::With(Box::new(value), self.fields()?)
            } else if self.is(Symbol::OpenBracket) {
                let error =
                    Diagnostic::new(Code::Misplaced, self.token().span, "brackets only make lists");

                return Err(self.report(error.with_help("Take one item with `.get(0)`")));
            } else {
                return Ok(value);
            };

            value = self.expression_of(kind, start)?;
        }
    }

    /// Whether a brace stands after the next token, on the same line. On a line of its own it would
    /// begin a map.
    fn brace_follows(&self) -> bool {
        self.is_after(1, Symbol::OpenBrace) && !self.token_after(1).starts_line
    }

    /// Reads a value. In the words of an `ask`, a name before a string is the agent and its prompt,
    /// and not a block, unless parentheses say so.
    fn primary(&mut self, blocks: bool) -> Result<Expression> {
        let token = self.token().clone();

        let kind = match token.kind {
            TokenKind::Name(_) if self.is_after(1, Symbol::DoubleArrow) => {
                let parameter = self.name("a parameter")?;
                self.lambda(vec![parameter])?
            }

            TokenKind::Name(_) if blocks && self.begins_labeled_block() => {
                ExpressionKind::Block(Box::new(self.block()?))
            }

            TokenKind::TypeName(_) if self.brace_follows() => {
                let name = self.type_name()?;
                ExpressionKind::Record(name, self.fields()?)
            }

            TokenKind::Name(text) => {
                self.advance();
                ExpressionKind::Name(text)
            }

            TokenKind::TypeName(text) => {
                self.advance();
                ExpressionKind::TypeName(text)
            }

            TokenKind::Number(text) => {
                self.advance();
                ExpressionKind::Number(text)
            }

            TokenKind::TextStart => return self.text(),
            TokenKind::Symbol(Symbol::OpenParen) => match self.lambda_parameters() {
                Some(parameters) => self.lambda(parameters)?,
                None => return self.parenthesized(),
            },

            TokenKind::Symbol(Symbol::OpenBracket) => {
                self.advance();
                ExpressionKind::List(self.separated(Symbol::CloseBracket, Self::expression)?)
            }

            TokenKind::Symbol(Symbol::OpenBrace) => {
                // It begins with its brace, so that stays on its line.
                ExpressionKind::Map(self.entries(Self::entry)?.0)
            }

            TokenKind::Keyword(keyword) => self.keyword_expression(keyword)?,
            // The lexer told what is wrong here, and the rest of the line can still be read.
            TokenKind::Invalid => {
                self.advance();
                ExpressionKind::Invalid
            }

            _ => return Err(self.no_value()),
        };

        self.expression_of(kind, token.span)
    }

    fn keyword_expression(&mut self, keyword: Keyword) -> Result<ExpressionKind> {
        let kind = match keyword {
            Keyword::True => ExpressionKind::Bool(true),
            Keyword::False => ExpressionKind::Bool(false),
            Keyword::None => ExpressionKind::None,

            Keyword::Ask => {
                self.advance();

                let agent = self.deeper(|parser| parser.postfix(false))?;

                if !self.same_line() {
                    return Err(self.expected_with_help(
                        "what to ask",
                        "Write the agent and then the prompt, as in `ask reviewer \"...\"`",
                    ));
                }

                let prompt = self.deeper(|parser| parser.postfix(false))?;

                return Ok(ExpressionKind::Ask(Box::new(agent), Box::new(prompt)));
            }

            Keyword::If => return self.condition(),
            Keyword::Match => return self.choice(),
            Keyword::For | Keyword::Parallel => return self.each(),
            _ => return Err(self.no_value()),
        };

        self.advance();

        Ok(kind)
    }

    fn no_value(&mut self) -> Failed {
        let token = self.token();
        let continues = self.lines_matter && token.starts_line && operator(&token.kind).is_some();

        if continues {
            let error = Diagnostic::new(
                Code::Order,
                token.span,
                format!("a line cannot start with {}", token.kind.describe()),
            );

            return self.report(error.with_help("Put it at the end of the line before"));
        }

        let statement = matches!(
            token.kind,
            TokenKind::Keyword(Keyword::Return | Keyword::Break | Keyword::Continue)
        );

        if statement && !token.starts_line {
            return self.expected_with_help(
                "a value",
                "Put statements between braces, as in `{ return }`",
            );
        }

        self.expected("a value")
    }

    fn parenthesized(&mut self) -> Result<Expression> {
        let start = self.advance().span;

        let inner = self.with_lines(false, |parser| {
            let inner = parser.expression()?;
            parser.expect(Symbol::CloseParen)?;

            Ok(inner)
        })?;

        self.expression_of(ExpressionKind::Group(Box::new(inner)), start)
    }

    /// The names in `(a, b) =>`, when that is what follows.
    fn lambda_parameters(&mut self) -> Option<Vec<Name>> {
        let mut names = Vec::new();
        let mut count = 1;

        while let TokenKind::Name(text) = &self.token_after(count).kind {
            names.push(Name { text: text.clone(), span: self.token_after(count).span });
            count += 1;

            if !self.is_after(count, Symbol::Comma) {
                break;
            }

            count += 1;
        }

        let found = self.is_after(count, Symbol::CloseParen)
            && self.is_after(count + 1, Symbol::DoubleArrow);

        if !found {
            return None;
        }

        self.at += count + 1;

        Some(names)
    }

    fn lambda(&mut self, parameters: Vec<Name>) -> Result<ExpressionKind> {
        self.expect(Symbol::DoubleArrow)?;

        let body = if self.is(Symbol::OpenBrace) {
            LambdaBody::Body(self.body()?)
        } else {
            LambdaBody::Value(self.expression()?)
        };

        Ok(ExpressionKind::Lambda(parameters, Box::new(body)))
    }

    /// Reads `"key" = value` of a map.
    fn entry(&mut self) -> Result<(Expression, Expression)> {
        if self.token().kind != TokenKind::TextStart {
            return Err(self.expected_with_help(
                "the key of a map in quotes",
                "Write `\"key\" = value`, or the name of a record before the brace",
            ));
        }

        let key = self.text()?;
        self.expect(Symbol::Equal)?;

        Ok((key, self.expression()?))
    }

    pub(super) fn text(&mut self) -> Result<Expression> {
        let start = self.advance().span;
        let mut pieces = Vec::new();

        loop {
            let token = self.advance();

            match token.kind {
                TokenKind::TextPiece(piece) => pieces.push(Piece::Text(piece, token.span)),

                TokenKind::InterpolationStart => {
                    let value = self.with_lines(false, |parser| {
                        if parser.token().kind == TokenKind::InterpolationEnd {
                            return Err(parser.expected_with_help(
                                "a value between the braces",
                                "Write `\\{` for the character itself",
                            ));
                        }

                        let value = parser.expression()?;

                        if parser.token().kind != TokenKind::InterpolationEnd {
                            return Err(parser.expected("`}`"));
                        }

                        parser.advance();

                        Ok(value)
                    })?;

                    pieces.push(Piece::Value(value));
                }

                // The lexer told about it, and what follows on its line is lost.
                TokenKind::TextEnd if token.never_came() => return Err(Failed),
                // The lexer always ends what it starts.
                _ => return self.expression_of(ExpressionKind::Text(pieces), start),
            }
        }
    }

    fn condition(&mut self) -> Result<ExpressionKind> {
        let mut branches = Vec::new();

        while self.is_word(Keyword::If) {
            let word = self.at;

            self.advance();

            let condition = self.expression()?;

            if self.same_line() && self.is(Symbol::Equal) {
                let error =
                    Diagnostic::new(Code::Misplaced, self.token().span, "`=` gives a value a name");

                return Err(self.report(error.with_help("Compare two values with `==`")));
            }

            let body = self.body_after(word, &condition)?;

            branches.push((condition, body));

            if !self.eat_else() {
                return Ok(ExpressionKind::If(branches, None));
            }
        }

        let word = self.at - 1;

        if !self.is(Symbol::OpenBrace) {
            return Err(self
                .expected_with_help("`{` or `if`", "Both sides of an `if` stand between braces"));
        }

        Ok(ExpressionKind::If(branches, Some(self.body_of(word)?)))
    }

    fn choice(&mut self) -> Result<ExpressionKind> {
        let word = self.at;

        self.advance();

        let value = self.expression()?;

        self.mark_body(word);

        let (arms, _) = self.braced(Self::arm)?;

        Ok(ExpressionKind::Match(Box::new(value), arms))
    }

    fn arm(&mut self) -> Result<Arm> {
        let start = self.token().span;
        let mut patterns = vec![self.pattern()?];

        while self.eat_word(Keyword::Or) {
            patterns.push(self.pattern()?);
        }

        self.expect(Symbol::DoubleArrow)?;

        let body = if self.is(Symbol::OpenBrace) {
            self.body()?
        } else {
            // One statement needs no braces, and a value is what the arm gives.
            let statement = self.deeper(Self::statement)?;
            let span = statement.span;

            body_of(vec![statement], span)
        };

        Ok(Arm { patterns, body, span: self.since(start) })
    }

    fn pattern(&mut self) -> Result<Pattern> {
        let start = self.token().span;

        let kind = match self.token().kind.clone() {
            TokenKind::Symbol(Symbol::Underscore) => {
                self.advance();
                PatternKind::Anything
            }

            TokenKind::Keyword(keyword @ (Keyword::True | Keyword::False)) => {
                self.advance();
                PatternKind::Bool(keyword == Keyword::True)
            }

            TokenKind::Keyword(Keyword::None) => {
                self.advance();
                PatternKind::None
            }

            TokenKind::Symbol(Symbol::Minus) => {
                self.advance();
                PatternKind::Number(format!("-{}", self.number()?))
            }

            TokenKind::Number(_) => PatternKind::Number(self.number()?),
            TokenKind::TextStart => PatternKind::Text(self.fixed_text()?),

            TokenKind::TypeName(_) => {
                let of = self.type_name()?;
                self.expect(Symbol::Dot)?;
                PatternKind::Value(of, self.name("a value of an enum")?)
            }

            TokenKind::Name(_) => {
                let name = self.name("a name")?;

                if self.eat(Symbol::OpenParen) {
                    let inner = self.deeper(Self::pattern)?;
                    self.expect(Symbol::CloseParen)?;
                    PatternKind::Inside(name, Box::new(inner))
                } else {
                    PatternKind::Name(name.text)
                }
            }

            _ => {
                return Err(self.expected_with_help("a pattern", "Use `_` for everything else"));
            }
        };

        Ok(Pattern { kind, span: self.since(start) })
    }

    fn number(&mut self) -> Result<String> {
        match self.token().kind.clone() {
            TokenKind::Number(text) => {
                self.advance();
                Ok(text)
            }

            _ => Err(self.expected("a number")),
        }
    }

    fn fixed_text(&mut self) -> Result<String> {
        let text = self.text()?;

        let ExpressionKind::Text(pieces) = text.kind else { return Err(Failed) };

        let mut fixed = String::new();

        for piece in pieces {
            let Piece::Text(part, _) = piece else {
                let error = Diagnostic::new(
                    Code::Misplaced,
                    text.span,
                    "a pattern is fixed, so it cannot hold `{...}`",
                );

                return Err(self.report(error.with_help("Compare the strings with `if` and `==`")));
            };

            fixed += &part;
        }

        Ok(fixed)
    }

    fn each(&mut self) -> Result<ExpressionKind> {
        let word = self.at;
        let parallel = self.eat_word(Keyword::Parallel);

        if !self.eat_word(Keyword::For) {
            return Err(self.expected("`for` after `parallel`"));
        }

        let item = self.name("the name of each item")?;

        if !self.eat_word(Keyword::In) {
            return Err(self.expected("`in`"));
        }

        let items = self.expression()?;

        let body = self.body_after(word, &items)?;

        Ok(ExpressionKind::For(Box::new(For { parallel, item, items, body })))
    }
}
