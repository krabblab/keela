use crate::token::{Keyword, Symbol, Token, TokenKind};
use crate::{Source, Span, SyntaxError};

/// Texts inside the braces of texts, and so on. Nobody reads more, and each level costs memory.
const MAX_TEXT_DEPTH: usize = 16;

/// How many errors one run reports.
pub(crate) const MAX_ERRORS: usize = 100;

/// The tokens of a file. The last one is always the end, and every error has a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    pub tokens: Vec<Token>,
    /// Where comments stand, for the formatter. They have no other meaning.
    pub comments: Vec<Span>,
    pub errors: Vec<SyntaxError>,
}

/// Splits a file into tokens. It reads on after an error, so one run finds them all.
pub fn lex(source: &Source) -> Lexed {
    let mut lexer = Lexer {
        text: source.text(),
        at: 0,
        starts_line: true,
        open: Vec::new(),
        out: Lexed { tokens: Vec::new(), comments: Vec::new(), errors: Vec::new() },
    };

    lexer.run();
    lexer.out
}

/// What the lexer is inside of.
enum Open {
    /// A brace of the code itself.
    Brace,
    /// The braces of an interpolation, which give way to the text around them.
    Interpolation(Quote),
}

#[derive(Clone, Copy)]
struct Quote {
    start: usize,
    /// Three quotes, so the text may span lines.
    long: bool,
    raw: bool,
    /// What each line of a long string starts with, by the line of its closing quotes.
    margin: usize,
}

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    starts_line: bool,
    open: Vec<Open>,
    out: Lexed,
}

impl Lexer<'_> {
    fn run(&mut self) {
        while let Some(next) = self.peek() {
            let start = self.at;

            match next {
                '\n' => {
                    self.at += 1;
                    self.leave_short_text(start);
                }

                ' ' | '\t' | '\r' => self.at += 1,

                '/' if self.rest().starts_with("//") => {
                    self.skip_while(|c| c != '\n');
                    self.out.comments.push(Span::new(start, self.at));
                }

                '"' => self.start_text(start, false),

                'r' if self.rest().starts_with("r\"") => {
                    self.at += 1;
                    self.start_text(start, true);
                }

                '0'..='9' => self.number(start),
                'a'..='z' | 'A'..='Z' | '_' => self.word(start),
                _ => self.symbol(start, next),
            }
        }

        let end = self.text.len();

        self.leave_text(end, |_| true);
        self.push(TokenKind::End, end);
    }

    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn skip_while(&mut self, fits: impl Fn(char) -> bool) {
        let rest = self.rest();

        self.at += rest.find(|c| !fits(c)).unwrap_or(rest.len());
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        let span = Span::new(start, self.at);

        self.out.tokens.push(Token { kind, span, starts_line: self.starts_line });
        self.starts_line = false;
    }

    fn error(&mut self, error: SyntaxError) {
        self.out.errors.push(error);

        // A file with this many is not Keela at all, and each one takes memory.
        if self.out.errors.len() >= MAX_ERRORS {
            self.at = self.text.len();
        }
    }

    fn word(&mut self, start: usize) {
        self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');

        let word = &self.text[start..self.at];

        let kind = if word == "_" {
            TokenKind::Symbol(Symbol::Underscore)
        } else if let Some(keyword) = Keyword::ALL.iter().find(|keyword| keyword.text() == word) {
            TokenKind::Keyword(*keyword)
        } else if word.starts_with(|c: char| c.is_ascii_uppercase()) {
            TokenKind::TypeName(word.to_owned())
        } else {
            TokenKind::Name(word.to_owned())
        };

        self.push(kind, start);
    }

    fn number(&mut self, start: usize) {
        self.digits();

        // `2.50` is one number, and `5.usd` is a number with something after it.
        let mut following = self.rest().chars();

        if following.next() == Some('.') && following.next().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
            self.digits();
        }

        let written = &self.text[start..self.at];
        let digits = written.replace('_', "");

        // A separator belongs between two digits.
        let loose = written.ends_with('_') || written.contains("__") || written.contains("_.");

        if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) || loose {
            self.skip_while(|c| c.is_ascii_alphanumeric() || c == '_');

            let written = &self.text[start..self.at];

            let error = SyntaxError::new(
                Span::new(start, self.at),
                format!("`{written}` is neither a number nor a name"),
            );

            self.error(error.with_help("Write units after a dot, as in `5.usd`"));
            self.push(TokenKind::Invalid, start);
        } else {
            self.push(TokenKind::Number(digits), start);
        }
    }

    fn digits(&mut self) {
        self.skip_while(|c| c.is_ascii_digit() || c == '_');
    }

    fn symbol(&mut self, start: usize, next: char) {
        if next == '}'
            && let Some(Open::Interpolation(quote)) = self.open.last()
        {
            let quote = *quote;

            self.open.pop();
            self.at += 1;
            self.push(TokenKind::InterpolationEnd, start);
            self.text_until_end(quote);

            return;
        }

        let found = Symbol::ALL.iter().find(|symbol| self.rest().starts_with(symbol.text()));

        // `=>` before `=` and so on is the order of the list. These two only look like Keela.
        let foreign = ["&&", "||", "!", ";", "'", "+=", "-=", "*=", "/="]
            .into_iter()
            .find(|text| self.rest().starts_with(text) && !self.rest().starts_with("!="));

        if let Some(text) = foreign {
            self.at += text.len();
            self.error(foreign_symbol(Span::new(start, self.at), text));
            self.push(TokenKind::Invalid, start);

            return;
        }

        let Some(symbol) = found else {
            self.at += next.len_utf8();
            // A whole word in another script is one mistake.
            self.skip_while(|c| c.is_alphanumeric() && !c.is_ascii());

            let written = &self.text[start..self.at];
            let error = SyntaxError::new(
                Span::new(start, self.at),
                format!("`{}` has no meaning in Keela", written.escape_debug()),
            );

            self.error(
                error.with_help("Outside of strings, use the letters a to z, digits, and `_`"),
            );
            self.push(TokenKind::Invalid, start);

            return;
        };

        match symbol {
            Symbol::OpenBrace => self.open.push(Open::Brace),

            Symbol::CloseBrace => {
                self.open.pop();
            }

            _ => {}
        }

        self.at += symbol.text().len();
        self.push(TokenKind::Symbol(*symbol), start);
    }

    fn start_text(&mut self, start: usize, raw: bool) {
        let long = self.rest().starts_with("\"\"\"");

        self.at += if long { 3 } else { 1 };

        let mut quote = Quote { start, long, raw, margin: 0 };

        self.push(TokenKind::TextStart, start);

        if long {
            quote.margin = self.margin();
            self.first_long_line(start);
        }

        self.text_until_end(quote);
    }

    /// The text of a long one starts on the line after its quotes.
    fn first_long_line(&mut self, start: usize) {
        let line = self.at + self.rest().find('\n').unwrap_or(self.rest().len());

        if self.text[self.at..line].trim().is_empty() {
            self.at = (line + 1).min(self.text.len());
        } else {
            let error = SyntaxError::new(
                Span::new(start, self.at),
                "a long string starts on the line after its quotes",
            );

            self.error(error.with_help("Add a new line after `\"\"\"`"));
        }
    }

    /// How far the closing quotes of a long text are indented, which every line may leave out.
    fn margin(&self) -> usize {
        self.rest()
            .lines()
            .skip(1)
            .find_map(|line| {
                let inner = line.trim_start_matches([' ', '\t']);

                inner.starts_with("\"\"\"").then_some(line.len() - inner.len())
            })
            .unwrap_or(0)
    }

    /// Reads the pieces of a text up to its end, or up to the next interpolation.
    fn text_until_end(&mut self, quote: Quote) {
        let mut piece = String::new();

        let mut piece_start = self.at;
        let closing = if quote.long { "\"\"\"" } else { "\"" };

        // After an interpolation the line goes on, and only new lines have a margin.
        if quote.long && self.text[..self.at].ends_with('\n') {
            self.skip_margin(quote);
        }

        loop {
            let start = self.at;

            if self.rest().starts_with(closing) {
                let own_line = self.closes_own_line();

                // The line break before the closing quotes only puts them on their own line.
                if quote.long && own_line {
                    piece.truncate(piece.strip_suffix('\n').map_or(piece.len(), str::len));
                }

                self.finish_piece(piece, piece_start);
                self.at += closing.len();

                // On the line of the opening quotes, those are the mistake that was told.
                if quote.long && !own_line && self.text[quote.start..start].contains('\n') {
                    let error = SyntaxError::new(
                        Span::new(start, self.at),
                        "the closing quotes of a long string stand on a line of their own",
                    );

                    self.error(error.with_help("Add a new line before `\"\"\"`"));
                }

                self.push(TokenKind::TextEnd, start);

                return;
            }

            let Some(next) = self.peek() else {
                self.finish_piece(piece, piece_start);
                self.unfinished(quote);

                return;
            };

            self.at += next.len_utf8();

            match next {
                '\n' if quote.long => {
                    piece.push('\n');
                    self.skip_margin(quote);
                }

                '\n' => {
                    self.at = start;
                    self.finish_piece(piece, piece_start);
                    self.unfinished(quote);

                    return;
                }

                '\r' if self.rest().starts_with('\n') => {}

                '\\' if !quote.raw => {
                    if let Some(c) = self.escape(start) {
                        piece.push(c);
                    }
                }

                '{' if !quote.raw => {
                    self.at = start;
                    self.finish_piece(std::mem::take(&mut piece), piece_start);
                    self.at = start + 1;

                    let depth =
                        self.open.iter().filter(|open| matches!(open, Open::Interpolation(_)));

                    if depth.count() < MAX_TEXT_DEPTH {
                        self.push(TokenKind::InterpolationStart, start);
                        self.open.push(Open::Interpolation(quote));

                        return;
                    }

                    let error = SyntaxError::new(
                        Span::new(start, self.at),
                        "strings are nested too deeply here",
                    );

                    self.error(error.with_help("Give the inner string a name with `const` first"));
                    piece_start = self.at;
                }

                '}' if !quote.raw => {
                    let error = SyntaxError::new(
                        Span::new(start, self.at),
                        "this `}` closes nothing in the string",
                    );

                    self.error(error.with_help("Write `\\}` for the character itself"));
                }

                _ => piece.push(next),
            }
        }
    }

    fn closes_own_line(&self) -> bool {
        let line = self.text[..self.at].rfind('\n').map_or(0, |index| index + 1);

        self.text[line..self.at].trim().is_empty()
    }

    fn skip_margin(&mut self, quote: Quote) {
        let blank =
            self.rest().bytes().take(quote.margin).take_while(|b| matches!(b, b' ' | b'\t'));

        self.at += blank.count();
    }

    fn finish_piece(&mut self, piece: String, start: usize) {
        if !piece.is_empty() {
            self.push(TokenKind::TextPiece(piece), start);
        }
    }

    fn unfinished(&mut self, quote: Quote) {
        let closing = if quote.long { "`\"\"\"`" } else { "`\"`" };

        let mut help = format!("Close it with {closing}");

        if !quote.long && self.at < self.text.len() {
            help += ", or start it with `\"\"\"` to write several lines";
        }

        let error = SyntaxError::new(Span::new(quote.start, self.at), "this string never ends")
            .with_help(help);

        self.error(error);
        self.push(TokenKind::TextEnd, self.at);
    }

    /// A short text ends with its line, also when the line ends inside its braces.
    fn leave_short_text(&mut self, at: usize) {
        self.leave_text(at, |quote| !quote.long);
        self.starts_line = true;
    }

    /// Ends the texts whose braces are still open, from the outermost one that must end here.
    fn leave_text(&mut self, at: usize, ends: impl Fn(&Quote) -> bool) {
        let outermost = self
            .open
            .iter()
            .position(|open| matches!(open, Open::Interpolation(quote) if ends(quote)));

        let Some(index) = outermost else { return };

        let after = std::mem::replace(&mut self.at, at);

        let quotes: Vec<_> = self
            .open
            .drain(index..)
            .filter_map(|open| match open {
                Open::Interpolation(quote) => Some(quote),
                Open::Brace => None,
            })
            .collect();

        let error = SyntaxError::new(Span::new(quotes[0].start, at), "this string never ends");

        // The parser waits for these. They belong to the line that ended.
        self.starts_line = false;

        for _ in &quotes {
            self.push(TokenKind::InterpolationEnd, at);
            self.push(TokenKind::TextEnd, at);
        }

        self.at = after;
        self.error(error.with_help("Close its braces and its quotes"));
    }

    fn escape(&mut self, start: usize) -> Option<char> {
        let next = self.peek();

        self.at += next.filter(|c| *c != '\n').map_or(0, char::len_utf8);

        let found = match next {
            Some('n') => Some('\n'),
            Some('t') => Some('\t'),
            Some('r') => Some('\r'),
            Some(c @ ('"' | '\\' | '{' | '}')) => Some(c),
            Some('u') => self.unicode(),
            _ => None,
        };

        if found.is_none() {
            let written = &self.text[start..self.at];

            let error = SyntaxError::new(
                Span::new(start, self.at),
                format!(
                    "`{}` is not an escape",
                    written.escape_debug().to_string().replace("\\\\", "\\")
                ),
            );

            self.error(error.with_help(
                "Use one of \\n \\t \\r \\\" \\\\ \\{ \\} \\u{...}, or start the string with `r\"` to \
                 keep every character",
            ));
        }

        found
    }

    /// Reads `{1f980}` after `\u`.
    fn unicode(&mut self) -> Option<char> {
        let digits = self.rest().strip_prefix('{')?;
        let length = digits.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(digits.len());
        let found = u32::from_str_radix(&digits[..length], 16).ok().and_then(char::from_u32);
        let closed = digits[length..].starts_with('}');

        self.at += 1 + length + usize::from(closed);
        found.filter(|_| closed)
    }
}

/// People arrive from other languages, so what they are used to gets an answer.
fn foreign_symbol(span: Span, text: &str) -> SyntaxError {
    let error = SyntaxError::new(span, format!("`{text}` has no meaning in Keela"));

    error.with_help(match text {
        "&&" => "Write `and`".to_owned(),
        "||" => "Write `or`".to_owned(),
        "!" => "Write `not`".to_owned(),
        ";" => "A new line ends a statement, so leave it out".to_owned(),
        "'" => "Strings start and end with `\"`".to_owned(),
        _ => format!("Write the whole sum, as in `total = total {} 1`", &text[..1]),
    })
}
