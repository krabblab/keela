mod expressions;
mod items;
mod statements;

use crate::lexer::{MAX_ERRORS, lex};
use crate::token::{Keyword, Symbol, Token, TokenKind};
use crate::tree::{File, Name, Type};
use crate::{Code, Diagnostic, Source, Span};

/// How deeply braces, parentheses, and expressions may be nested. A level of braces around
/// statements or fields counts twice, once for the braces and once for what is in them. With
/// this, an optimized parser needs less than half of the one megabyte that Windows gives a program.
pub const MAX_DEPTH: u16 = 64;

/// How tall the tree of an expression may grow. A long chain such as `a + b + c` is tall without
/// being nested. Whoever walks the tree can use recursion because of this.
pub const MAX_HEIGHT: u16 = 200;

/// A file as far as it could be read. The tree is whole only when there are no errors. It leaves out
/// what has no meaning, such as commas, which whoever needs them finds with [`lex`].
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub file: File,
    /// Where comments stand, for the formatter.
    pub comments: Vec<Span>,
    /// What only the parser knows about some tokens, in the order of the file, for the formatter.
    pub(crate) marks: Vec<(usize, Mark)>,
    /// In the order of the file.
    pub errors: Vec<Diagnostic>,
}

/// What a token means for the layout, by the place where the token starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// It stands on a line of its own and belongs to the line before.
    Joins,
    /// It is a `<` or `>` around types, and no comparison.
    Angle,
    /// It closes a list, whose last entry may have a comma.
    EndsList,
    /// It is a word with a body that follows somewhere, such as `if`.
    Word,
    /// It opens the body of the last such word that has none yet.
    Body,
}

/// Reads a whole file and reports every mistake in it, not only the first one.
pub fn parse(source: &Source) -> Parsed {
    let lexed = lex(source);

    let mut parser = Parser {
        tokens: lexed.tokens,
        at: 0,
        entry_at: 0,
        value_end: 0,
        lines_matter: true,
        depth: 0,
        unclosed_at: None,
        errors: lexed.errors,
        marks: Vec::new(),
    };

    let file = parser.file();
    let mut errors = parser.errors;

    errors.sort_by_key(|error| error.span.start);
    errors.truncate(MAX_ERRORS);

    // A list is marked at its end, after everything in it.
    let mut marks = parser.marks;

    marks.sort_by_key(|(at, _)| *at);

    Parsed { file, comments: lexed.comments, marks, errors }
}

/// An error was reported, and whoever can continue after it does.
struct Failed;

type Result<T> = std::result::Result<T, Failed>;

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    /// Where the entry or declaration that is being read began.
    entry_at: usize,
    /// The token after the last expression that was read whole.
    value_end: usize,
    /// Inside parentheses and brackets a new line is only space.
    lines_matter: bool,
    depth: u16,
    /// The token at which a missing brace was noticed, so the braces around it are not blamed too.
    unclosed_at: Option<usize>,
    errors: Vec<Diagnostic>,
    marks: Vec<(usize, Mark)>,
}

impl Parser {
    fn token(&self) -> &Token {
        self.token_after(0)
    }

    fn token_after(&self, count: usize) -> &Token {
        // The last token is the end of the file, and nothing moves past it.
        &self.tokens[(self.at + count).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.token().clone();

        if token.kind != TokenKind::End {
            self.at += 1;
        }

        token
    }

    fn previous_span(&self) -> Span {
        self.at.checked_sub(1).map(|index| self.tokens[index].span).unwrap_or_default()
    }

    /// The place from a token up to the last one that was read.
    fn since(&self, start: Span) -> Span {
        start.to(self.previous_span())
    }

    /// Whether the next token still belongs to this statement.
    fn same_line(&self) -> bool {
        !self.lines_matter || !self.token().starts_line
    }

    fn is(&self, symbol: Symbol) -> bool {
        self.token().kind == TokenKind::Symbol(symbol)
    }

    fn is_after(&self, count: usize, symbol: Symbol) -> bool {
        self.token_after(count).kind == TokenKind::Symbol(symbol)
    }

    fn is_word(&self, keyword: Keyword) -> bool {
        self.token().kind == TokenKind::Keyword(keyword)
    }

    fn eat(&mut self, symbol: Symbol) -> bool {
        let found = self.is(symbol);

        if found {
            self.advance();
        }

        found
    }

    /// Reads an `else`, which may stand on the line after its brace.
    fn eat_else(&mut self) -> bool {
        let after_brace = self
            .at
            .checked_sub(1)
            .is_some_and(|index| self.tokens[index].kind == TokenKind::Symbol(Symbol::CloseBrace));

        if self.is_word(Keyword::Else) && self.token().starts_line && after_brace {
            self.mark(Mark::Joins);
        }

        self.eat_word(Keyword::Else)
    }

    fn eat_word(&mut self, keyword: Keyword) -> bool {
        let found = self.is_word(keyword);

        if found {
            self.advance();
        }

        found
    }

    fn mark(&mut self, mark: Mark) {
        self.marks.push((self.token().span.start, mark));
    }

    fn report(&mut self, error: Diagnostic) -> Failed {
        // The lexer has told about an invalid token already.
        let told = self.token().kind == TokenKind::Invalid
            || self.errors.iter().any(|earlier| earlier.span.start == error.span.start);

        if !told {
            self.errors.push(error);
        }

        if self.errors.len() >= MAX_ERRORS {
            self.at = self.tokens.len() - 1;
        }

        Failed
    }

    /// Says what was expected in place of the next token.
    fn expected(&mut self, what: &str) -> Failed {
        let error = self.expectation(what);

        self.report(error)
    }

    fn expected_with_help(&mut self, what: &str, help: &str) -> Failed {
        let error = self.expectation(what).with_help(help);

        self.report(error)
    }

    fn expectation(&self, what: &str) -> Diagnostic {
        let token = self.token();

        // What is missing belongs at the end of the line, and not before the next one.
        if self.lines_matter && token.starts_line && self.at > self.entry_at {
            let end = self.previous_span().end;

            return Diagnostic::new(
                Code::Unexpected,
                Span::new(end, end),
                format!("expected {what}, found a new line"),
            );
        }

        Diagnostic::new(
            Code::Unexpected,
            token.span,
            format!("expected {what}, found {}", token.kind.describe()),
        )
    }

    fn expect(&mut self, symbol: Symbol) -> Result<()> {
        if self.eat(symbol) { Ok(()) } else { Err(self.expected(&format!("`{}`", symbol.text()))) }
    }

    /// Runs one level deeper, unless that is too deep.
    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= MAX_DEPTH {
            let error =
                Diagnostic::new(Code::TooMuch, self.token().span, "this is nested too deeply");

            return Err(self.report(error.with_help("Give the inner parts names with `const`")));
        }

        self.depth += 1;

        let result = read(self);

        self.depth -= 1;

        result
    }

    fn with_lines<T>(&mut self, matter: bool, read: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.lines_matter, matter);
        let result = read(self);

        self.lines_matter = before;
        result
    }

    /// Reads what stands between commas, after the opening symbol and up to the closing one.
    fn separated<T>(
        &mut self,
        close: Symbol,
        mut read: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        self.with_lines(false, |parser| {
            let mut found = Vec::new();

            while !parser.is(close) {
                found.push(parser.deeper(&mut read)?);

                if !parser.eat(Symbol::Comma) && !parser.is(close) {
                    return Err(parser.expected(&format!("`,` or `{}`", close.text())));
                }
            }

            parser.mark(Mark::EndsList);
            parser.advance();

            Ok(found)
        })
    }

    /// Reads what stands between braces, each on its own line or after a comma. An entry with an
    /// error is left out, and the ones after it are still read.
    fn braced<T>(&mut self, read: impl FnMut(&mut Self) -> Result<T>) -> Result<(Vec<T>, Span)> {
        // On one line with a value such as `Red`, the brace would begin a record of that name.
        let begins_record = self.at > 0
            && self.value_end == self.at
            && matches!(self.tokens[self.at - 1].kind, TokenKind::TypeName(_));

        if self.is(Symbol::OpenBrace) && self.token().starts_line && !begins_record {
            self.mark(Mark::Joins);
        }

        self.entries(read)
    }

    fn entries<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<(Vec<T>, Span)> {
        let open = self.token().span;

        self.expect(Symbol::OpenBrace)?;

        self.with_lines(true, |parser| {
            let mut found = Vec::new();

            while !parser.eat(Symbol::CloseBrace) {
                if parser.brace_is_missing(open) {
                    break;
                }

                let start = parser.at;
                parser.entry_at = start;

                let result = parser.deeper(&mut read).and_then(|entry| {
                    let ended = parser.eat(Symbol::Comma)
                        || parser.token().starts_line
                        || parser.is(Symbol::CloseBrace)
                        || parser.token().kind == TokenKind::End;

                    if ended { Ok(entry) } else { Err(parser.unfinished_line()) }
                });

                match result {
                    Ok(entry) => found.push(entry),
                    Err(Failed) => parser.recover(start),
                }
            }

            Ok((found, parser.since(open)))
        })
    }

    fn unfinished_line(&mut self) -> Failed {
        let what = "a new line or `}`";

        // Other languages call a function like this.
        match (&self.token().kind, self.at.checked_sub(1).map(|index| &self.tokens[index].kind)) {
            (TokenKind::TextStart, Some(TokenKind::Name(name))) => {
                let help = format!("Give values to a function in parentheses, as in `{name}(...)`");

                self.expected_with_help(what, &help)
            }

            _ => self.expected(what),
        }
    }

    /// Notices that a brace was never closed: the file ends, or something begins that stands only
    /// at the top of a file.
    fn brace_is_missing(&mut self, open: Span) -> bool {
        let token = self.token();

        let missing = token.kind == TokenKind::End || token.starts_line && self.begins_item();

        if missing && self.unclosed_at != Some(self.at) {
            self.unclosed_at = Some(self.at);

            // With the errors at their limit, the rest of the file was never looked at.
            if self.errors.len() < MAX_ERRORS {
                let error = Diagnostic::new(Code::Brace, open, "this `{` is never closed");

                self.report(error.with_help("Add the missing `}`"));
            }
        }

        missing
    }

    /// Whether the next token begins something that only the top of a file can hold.
    fn begins_item(&self) -> bool {
        matches!(
            self.token().kind,
            TokenKind::Keyword(
                Keyword::Fn | Keyword::Pub | Keyword::Use | Keyword::Record | Keyword::Enum
            )
        ) && !self.is_after(1, Symbol::Equal)
            && !self.is_after(1, Symbol::Colon)
    }

    /// Continues after an error in what began at a token: on the next line that is outside of
    /// everything it opened. A forgotten parenthesis is given up at the next statement.
    fn recover(&mut self, start: usize) {
        let mut open = Open::default();

        for index in start..self.at {
            open.follow(index, &self.tokens[index]);
        }

        // In `tools = [read` before the next line, the bracket is what was forgotten. One that
        // ends its line has its items below, and then the mistake is among them.
        if self.token().starts_line {
            open.forget_while(|index| !self.ends_line(index));
        }

        loop {
            let token = self.token();

            let certain = matches!(
                token.kind,
                TokenKind::Keyword(Keyword::Const | Keyword::Var | Keyword::Return)
            );

            let done = match token.kind {
                TokenKind::End => true,
                // It closes what is around the mistake, whatever parentheses were forgotten.
                TokenKind::Symbol(Symbol::CloseBrace) => open.braces == 0,

                _ => {
                    let outside = open.found.is_empty() || certain && open.braces == 0;

                    let next = self.at > start && outside;

                    token.starts_line && (next || self.begins_item())
                }
            };

            if done {
                return;
            }

            open.follow(self.at, token);
            self.at += 1;
        }
    }

    fn ends_line(&self, index: usize) -> bool {
        self.tokens.get(index + 1).is_none_or(|next| next.starts_line)
    }

    fn name(&mut self, what: &str) -> Result<Name> {
        let token = self.token().clone();

        match token.kind {
            TokenKind::Name(text) => {
                self.advance();
                Ok(Name { text, span: token.span })
            }

            TokenKind::TypeName(text) => {
                let mut small = text.clone();

                // `MAX_ROUNDS` is how other languages write a constant.
                if text.chars().any(|c| c.is_ascii_lowercase()) {
                    small[..1].make_ascii_lowercase();
                } else {
                    small.make_ascii_lowercase();
                }

                let error = Diagnostic::new(
                    Code::Name,
                    token.span,
                    format!("only types start with a capital letter, and `{text}` is {what}"),
                );

                Err(self.report(error.with_help(format!("Write `{small}`"))))
            }

            TokenKind::Keyword(keyword) => {
                let word = keyword.text();

                let error = Diagnostic::new(
                    Code::Name,
                    token.span,
                    format!("`{word}` has a meaning of its own, so it cannot be {what}"),
                );

                Err(self.report(error.with_help("Choose another name")))
            }

            _ => Err(self.expected(what)),
        }
    }

    /// After a dot or before `=` a keyword cannot mean anything else, so it can name a field.
    fn field_name(&mut self) -> Result<Name> {
        if let TokenKind::Keyword(keyword) = self.token().kind {
            let span = self.advance().span;

            return Ok(Name { text: keyword.text().to_owned(), span });
        }

        self.name("the name of a field")
    }

    fn type_name(&mut self) -> Result<Name> {
        let token = self.token().clone();

        match token.kind {
            TokenKind::TypeName(text) => {
                self.advance();
                Ok(Name { text, span: token.span })
            }

            TokenKind::Name(text) => {
                let mut capital = text.clone();

                // A name in another alphabet has an error already, and no first letter to change.
                if let Some(first) = capital.get_mut(..1) {
                    first.make_ascii_uppercase();
                }

                let error = Diagnostic::new(
                    Code::Name,
                    token.span,
                    format!("types start with a capital letter, and `{text}` does not"),
                );

                Err(self.report(error.with_help(format!("Write `{capital}`"))))
            }

            _ => Err(self.expected("a type")),
        }
    }

    fn type_of(&mut self) -> Result<Type> {
        let name = self.type_name()?;
        let start = name.span;

        if self.same_line() && self.is(Symbol::Less) {
            self.mark(Mark::Angle);
            self.advance();

            if self.is(Symbol::Greater) {
                return Err(self.expected("a type"));
            }

            let (found, end) = self.with_lines(false, Self::type_arguments)?;

            return Ok(Type { name, arguments: found, span: start.to(end) });
        }

        Ok(Type { name, arguments: Vec::new(), span: start })
    }

    /// Reads types up to the closing `>`, and tells where that is.
    fn type_arguments(&mut self) -> Result<(Vec<Type>, Span)> {
        let mut found = Vec::new();

        loop {
            found.push(self.deeper(Self::type_of)?);

            let span = self.token().span;

            // In `List<Int>=` the last two symbols only look like one. Its `=` is still to read.
            if self.is(Symbol::GreaterEqual) {
                self.mark(Mark::Angle);

                self.tokens[self.at] = Token {
                    kind: TokenKind::Symbol(Symbol::Equal),
                    span: Span::new(span.start + 1, span.end),
                    starts_line: false,
                };

                return Ok((found, Span::new(span.start, span.start + 1)));
            }

            let comma = self.eat(Symbol::Comma);
            let span = self.token().span;

            if self.is(Symbol::Greater) {
                self.mark(Mark::Angle);
                self.advance();

                return Ok((found, span));
            }

            if !comma {
                return Err(self.expected("`,` or `>`"));
            }
        }
    }
}

/// What a mistake opened and did not close yet.
#[derive(Default)]
struct Open {
    /// Where each one stands, and what closes it.
    found: Vec<(usize, TokenKind)>,
    braces: usize,
}

impl Open {
    fn follow(&mut self, index: usize, token: &Token) {
        let brace = TokenKind::Symbol(Symbol::CloseBrace);

        let closing = match token.kind {
            TokenKind::Symbol(Symbol::OpenBrace) => brace.clone(),
            TokenKind::Symbol(Symbol::OpenParen) => TokenKind::Symbol(Symbol::CloseParen),
            TokenKind::Symbol(Symbol::OpenBracket) => TokenKind::Symbol(Symbol::CloseBracket),
            TokenKind::InterpolationStart => TokenKind::InterpolationEnd,

            TokenKind::Symbol(Symbol::CloseParen | Symbol::CloseBracket) => {
                self.close(&token.kind);

                return;
            }

            // It also ends the parentheses inside, which someone forgot.
            TokenKind::Symbol(Symbol::CloseBrace) | TokenKind::InterpolationEnd => {
                self.forget_while(|_| true);
                self.close(&token.kind);

                return;
            }

            // The string swallowed the rest of its line, with what would have closed these.
            _ if token.never_came() => {
                self.forget_while(|_| true);

                return;
            }

            _ => return,
        };

        self.braces += usize::from(closing == brace);
        self.found.push((index, closing));
    }

    fn close(&mut self, kind: &TokenKind) {
        if self.found.pop_if(|(_, closing)| closing == kind).is_some() {
            self.braces -= usize::from(*kind == TokenKind::Symbol(Symbol::CloseBrace));
        }
    }

    /// Gives up the innermost parentheses and brackets that fit.
    fn forget_while(&mut self, fits: impl Fn(usize) -> bool) {
        let parentheses = [Symbol::CloseParen, Symbol::CloseBracket].map(TokenKind::Symbol);

        while self
            .found
            .pop_if(|(index, kind)| parentheses.contains(kind) && fits(*index))
            .is_some()
        {}
    }
}
