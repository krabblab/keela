//! The one way that Keela is laid out.
//!
//! A line ends where the author ended it: nothing is wrapped or put together. The formatter decides
//! about everything else, which is the space inside of a line, how far it is indented, empty lines,
//! and the commas at the end of lines.

use std::fmt::Write;
use std::hash::{DefaultHasher, Hasher};

use crate::parser::{Mark, Parsed};
use crate::source::MAX_SOURCE_BYTES;
use crate::tree::File;
use crate::{Diagnostic, Keyword, Source, Span, Symbol, Token, TokenKind, lex, parse};

const STEP: usize = 2;

/// Why a file was not formatted.
#[derive(Debug, Clone, PartialEq)]
pub enum FormatError {
    /// It has mistakes, so nobody knows for sure what it means.
    Mistakes(Vec<Diagnostic>),
    /// The result would be larger than a file can be.
    TooLarge,
    /// The result would mean something else. That is a mistake of Keela.
    Changed,
}

/// Returns a file as it should look.
///
/// # Errors
///
/// Fails when the file cannot be read, and when the result would not mean the same.
pub fn format(source: &Source) -> Result<String, FormatError> {
    let parsed = parse(source);

    if !parsed.errors.is_empty() {
        return Err(FormatError::Mistakes(parsed.errors));
    }

    let text = Formatter::new(source, &parsed).run();

    // It costs a second reading, and no file is worth less than that.
    let again = Source::new(source.name(), text.as_str()).map_err(|_| FormatError::TooLarge)?;
    let read = parse(&again);

    let same = read.errors.is_empty()
        && read.comments.len() == parsed.comments.len()
        && meaning(&read.file) == meaning(&parsed.file);

    if same { Ok(text) } else { Err(FormatError::Changed) }
}

/// A number for everything in a tree except its places.
fn meaning(file: &File) -> u64 {
    struct Digest(DefaultHasher);

    impl Write for Digest {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.write(text.as_bytes());

            Ok(())
        }
    }

    let mut digest = Digest(DefaultHasher::new());

    write!(digest, "{file:+?}").expect("a digest takes everything");

    digest.0.finish()
}

/// A token or a comment, with what the layout needs to know about it.
struct Part {
    kind: Kind,
    span: Span,
    joins: bool,
    ends_list: bool,
    begins_body: bool,
    /// The tokens around it, with only comments between.
    token_before: Option<usize>,
    token_after: usize,
    /// Whether a line ends before the token after it.
    ends_line: bool,
}

#[derive(Clone, PartialEq)]
enum Kind {
    Comment,
    /// The `<` and `>` around types.
    OpenAngle,
    CloseAngle,
    Token(TokenKind),
}

impl Kind {
    fn is(&self, symbol: Symbol) -> bool {
        *self == Self::Token(TokenKind::Symbol(symbol))
    }

    fn opens(&self) -> bool {
        matches!(
            self,
            Self::OpenAngle
                | Self::Token(
                    TokenKind::InterpolationStart
                        | TokenKind::Symbol(
                            Symbol::OpenBrace | Symbol::OpenBracket | Symbol::OpenParen
                        )
                )
        )
    }

    fn closes(&self) -> bool {
        matches!(
            self,
            Self::CloseAngle
                | Self::Token(
                    TokenKind::InterpolationEnd
                        | TokenKind::Symbol(
                            Symbol::CloseBrace | Symbol::CloseBracket | Symbol::CloseParen
                        )
                )
        )
    }
}

/// Something that is open, such as a brace, or the whole file.
struct Open {
    /// How far the line that closes it is indented.
    indent: usize,
    /// How far each line in it is indented, unless it goes on with the one before.
    inside: usize,
    /// How far the last line was indented that began in it, and not in something deeper.
    line: usize,
    /// How far the line was indented with the last word that a body belongs to, such as `if`.
    word: Option<usize>,
    holds: Holds,
}

#[derive(Clone, Copy, PartialEq)]
enum Holds {
    /// Each line is an entry of its own, as between braces.
    Entries,
    /// A new line is only space.
    Values,
    /// One value, in parentheses that only say what comes first.
    Group,
}

/// The string that is being written.
#[derive(Clone, Copy)]
struct Text {
    /// How far the lines of a long string were indented, and how far they will be.
    margin: Option<(usize, usize)>,
}

struct Formatter<'a> {
    text: &'a str,
    parts: Vec<Part>,
    out: String,
    /// What is open, from the file itself to the innermost.
    open: Vec<Open>,
    /// The strings around the code that is being written.
    texts: Vec<Text>,
    /// Where the last token ends in the result, which is before a comment after it.
    token_end: usize,
    /// Whether the last token is a sign, and not a subtraction.
    signs: bool,
}

impl<'a> Formatter<'a> {
    fn new(source: &'a Source, parsed: &Parsed) -> Self {
        Self {
            text: source.text(),
            parts: parts(source, parsed),
            out: String::with_capacity(source.text().len()),
            open: vec![Open { indent: 0, inside: 0, line: 0, word: None, holds: Holds::Entries }],
            texts: Vec::new(),
            token_end: 0,
            signs: false,
        }
    }

    fn run(mut self) -> String {
        let mut last: Option<usize> = None;

        for at in 0..self.parts.len() {
            // The caller refuses a result that is too large, so the rest is not needed.
            let is_full = self.out.len() > MAX_SOURCE_BYTES;

            if is_full || self.parts[at].kind == Kind::Token(TokenKind::End) {
                break;
            }

            if self.inside_text(at) {
                self.text_part(at);
            } else {
                if self.is_loose_comma(at) {
                    continue;
                }

                self.space(last, at);
                self.write(at);
            }

            last = Some(at);
        }

        if !self.out.is_empty() {
            self.out.push('\n');
        }

        self.out
    }

    /// Whether a part belongs to a string itself, and not to the code between its braces.
    fn inside_text(&self, at: usize) -> bool {
        matches!(
            self.parts[at].kind,
            Kind::Token(
                TokenKind::TextPiece(_) | TokenKind::InterpolationStart | TokenKind::TextEnd
            )
        )
    }

    fn token_after(&self, at: usize) -> usize {
        self.parts[at].token_after
    }

    fn token_before(&self, at: usize) -> Option<usize> {
        self.parts[at].token_before
    }

    /// What the next token stands in. The parser accepted the file, so whatever closes was open.
    fn innermost(&self) -> &Open {
        self.open.last().expect("the file itself stays open")
    }

    fn innermost_mut(&mut self) -> &mut Open {
        self.open.last_mut().expect("the file itself stays open")
    }

    fn open(&mut self, indent: usize, holds: Holds) {
        self.open.push(Open { indent, inside: indent + STEP, line: indent, word: None, holds });
    }

    /// How many lines end between two parts.
    fn lines_between(&self, before: usize, at: usize) -> usize {
        let gap = &self.text[self.parts[before].span.end..self.parts[at].span.start];

        gap.matches('\n').count()
    }

    /// Whether nothing needs this comma, because a line or a bracket ends there anyway.
    fn is_loose_comma(&self, at: usize) -> bool {
        if !self.parts[at].kind.is(Symbol::Comma) {
            return false;
        }

        let ends_line = self.parts[at].ends_line;
        let next = &self.parts[self.token_after(at)];

        if self.innermost().holds == Holds::Entries {
            // Without it, a field with this name would go on with the value before.
            let is_else = next.kind == Kind::Token(TokenKind::Keyword(Keyword::Else));

            return !is_else && (ends_line || next.kind.closes());
        }

        !ends_line && next.ends_list
    }

    /// Writes what stands before a part: nothing, a space, or the end of a line and what the next
    /// one is indented with.
    fn space(&mut self, last: Option<usize>, at: usize) {
        let Some(last) = last else {
            self.begin_line(at);

            return;
        };

        let part = &self.parts[at];
        let after_comment = self.parts[last].kind == Kind::Comment;

        let joins = (part.joins || part.kind.is(Symbol::Comma)) && !after_comment;
        let lines = if joins { 0 } else { self.lines_between(last, at) };

        if lines == 0 {
            if self.needs_space(last, at) {
                self.out.push(' ');
            }

            return;
        }

        // A list that has its bracket on the next line ends each of its lines the same way.
        if part.ends_list
            && let Some(entry) = self.token_before(at)
            && !self.out[..self.token_end].ends_with(',')
            && !self.parts[entry].kind.opens()
        {
            self.out.insert(self.token_end, ',');
        }

        self.out.push('\n');

        if lines > 1 && !self.begins_block(last) && !self.parts[at].kind.closes() {
            self.out.push('\n');
        }

        self.begin_line(at);
    }

    /// Whether a part ends the line of an opening brace, itself or as the comment after it.
    fn begins_block(&self, at: usize) -> bool {
        let part = &self.parts[at];

        part.kind.opens()
            || part.token_before.is_some_and(|before| {
                before + 1 == at
                    && part.kind == Kind::Comment
                    && self.parts[before].kind.opens()
                    && self.lines_between(before, at) == 0
            })
    }

    fn begin_line(&mut self, at: usize) {
        let mut next = at;

        // A comment stands with what follows it, and a comma that is left out is nothing to follow.
        if self.parts[at].kind == Kind::Comment {
            next = self.token_after(at);

            if self.is_loose_comma(next) {
                next = self.token_after(next);
            }
        }

        let goes_on = self.goes_on(next);
        let closes = self.parts[at].kind.closes();
        let open = self.innermost_mut();

        let indent = match goes_on {
            _ if closes => open.indent,
            Some(GoesOn::Operation) if open.holds == Holds::Group => open.inside,
            Some(_) => open.inside + STEP,
            None => open.inside,
        };

        if closes {
            // What follows on this line belongs to what is around the bracket.
            if let Some(around) = self.open.iter_mut().nth_back(1) {
                around.line = indent;
            }
        } else {
            open.line = indent;

            if goes_on.is_none() {
                open.word = None;
            }
        }

        self.out.extend(std::iter::repeat_n(' ', indent));
    }

    /// Whether the line of a token goes on with what the line before began.
    fn goes_on(&self, at: usize) -> Option<GoesOn> {
        let before = self.token_before(at)?;
        let (kind, before_kind) = (&self.parts[at].kind, &self.parts[before].kind);

        if kind.closes() || *kind == Kind::Token(TokenKind::End) || before_kind.opens() {
            return None;
        }

        if kind.is(Symbol::Dot) {
            return Some(GoesOn::Value);
        }

        if before_kind.is(Symbol::Comma) {
            return None;
        }

        if *kind == Kind::Token(TokenKind::Keyword(Keyword::Else)) {
            return (!before_kind.is(Symbol::CloseBrace)).then_some(GoesOn::Value);
        }

        if let Some(goes_on) = self.waits(before) {
            return Some(goes_on);
        }

        if self.innermost().holds != Holds::Entries {
            let operation = self.is_operation(at).then_some(GoesOn::Operation);

            return operation.or(Some(GoesOn::Value));
        }

        let binds = [Symbol::Equal, Symbol::Colon, Symbol::Arrow, Symbol::DoubleArrow];

        binds.into_iter().any(|symbol| kind.is(symbol)).then_some(GoesOn::Value)
    }

    /// Whether a token cannot be the last one of what it stands in.
    fn waits(&self, at: usize) -> Option<GoesOn> {
        if self.is_operation(at) {
            return Some(GoesOn::Operation);
        }

        match &self.parts[at].kind {
            Kind::Token(TokenKind::Symbol(
                Symbol::Equal | Symbol::Colon | Symbol::Arrow | Symbol::DoubleArrow | Symbol::Dot,
            )) => Some(GoesOn::Value),

            Kind::Token(TokenKind::Keyword(keyword)) if !self.names_field(at) => (!matches!(
                keyword,
                Keyword::Return
                    | Keyword::Break
                    | Keyword::Continue
                    | Keyword::True
                    | Keyword::False
                    | Keyword::None
            ))
            .then_some(GoesOn::Value),

            _ => None,
        }
    }

    fn is_operation(&self, at: usize) -> bool {
        match self.parts[at].kind {
            Kind::Token(TokenKind::Symbol(symbol)) => is_operator(symbol),

            Kind::Token(TokenKind::Keyword(Keyword::And | Keyword::Or | Keyword::Not)) => {
                !self.names_field(at)
            }

            _ => false,
        }
    }

    /// After a dot a keyword is only a name.
    fn names_field(&self, at: usize) -> bool {
        self.token_before(at).is_some_and(|before| self.parts[before].kind.is(Symbol::Dot))
    }

    /// Whether a value can end with this token.
    fn ends_value(&self, at: usize) -> bool {
        match &self.parts[at].kind {
            Kind::CloseAngle => true,
            Kind::Comment | Kind::OpenAngle => false,

            Kind::Token(kind) => match kind {
                TokenKind::Name(_)
                | TokenKind::TypeName(_)
                | TokenKind::Number(_)
                | TokenKind::TextEnd => true,

                TokenKind::Keyword(Keyword::True | Keyword::False | Keyword::None) => true,
                TokenKind::Keyword(_) => self.names_field(at),

                TokenKind::Symbol(symbol) => matches!(
                    symbol,
                    Symbol::CloseParen
                        | Symbol::CloseBracket
                        | Symbol::CloseBrace
                        | Symbol::Question
                        | Symbol::Underscore
                ),

                _ => false,
            },
        }
    }

    fn needs_space(&self, last: usize, at: usize) -> bool {
        let (before, kind) = (&self.parts[last].kind, &self.parts[at].kind);

        if *kind == Kind::Comment {
            return true;
        }

        if before.is(Symbol::OpenBrace) {
            return !kind.is(Symbol::CloseBrace);
        }

        if before.opens() || before.is(Symbol::Dot) || self.signs {
            return false;
        }

        let attached =
            [Symbol::Comma, Symbol::Colon, Symbol::Question, Symbol::Dot, Symbol::CloseBrace];

        match attached.into_iter().find(|symbol| kind.is(*symbol)) {
            Some(symbol) => return symbol == Symbol::CloseBrace,
            None if kind.closes() || *kind == Kind::OpenAngle => return false,

            None => {}
        }

        // What stands before the parenthesis of a call is called.
        !(kind.is(Symbol::OpenParen) && self.ends_value(last))
    }

    fn write(&mut self, at: usize) {
        let part = &self.parts[at];
        let written = self.text[part.span.start..part.span.end].trim_end();

        if part.kind == Kind::Comment {
            self.out.push_str(written);

            return;
        }

        let kind = part.kind.clone();
        let sign = kind.is(Symbol::Minus) && self.is_sign(at);

        self.out.push_str(written);
        self.token_end = self.out.len();
        self.signs = sign;

        if kind.opens() {
            self.open_bracket(at);
        } else if kind.closes() {
            self.open.pop();
        } else if self.has_body(at) {
            let open = self.innermost_mut();

            open.word = Some(open.line);
        }

        match kind {
            Kind::Token(TokenKind::TextStart) => self.begin_text(at),
            Kind::Token(TokenKind::InterpolationEnd) => self.go_on_with_text(at),

            _ => {}
        }
    }

    fn open_bracket(&mut self, at: usize) {
        let kind = &self.parts[at].kind;
        let around = self.innermost();

        // A body belongs to its word, and what stands between them can take several lines.
        let indent = match around.word {
            Some(word) if self.parts[at].begins_body => word,
            _ => around.line,
        };

        let is_call = self.token_before(at).is_some_and(|before| self.ends_value(before));

        let holds = if kind.is(Symbol::OpenBrace) {
            Holds::Entries
        } else if kind.is(Symbol::OpenParen) && !is_call {
            Holds::Group
        } else {
            Holds::Values
        };

        self.open(indent, holds);
    }

    /// Whether a body follows this word, after a condition or parameters.
    fn has_body(&self, at: usize) -> bool {
        let is_word = matches!(
            self.parts[at].kind,
            Kind::Token(TokenKind::Keyword(
                Keyword::Fn
                    | Keyword::If
                    | Keyword::Else
                    | Keyword::For
                    | Keyword::While
                    | Keyword::Match
            ))
        );

        is_word && !self.names_field(at)
    }

    fn is_sign(&self, at: usize) -> bool {
        let Some(before) = self.token_before(at) else { return true };

        let begins_entry = self.innermost().holds == Holds::Entries && self.parts[before].ends_line;

        begins_entry || !self.ends_value(before)
    }

    /// Strings are written as they are. A long one moves with the code around it, and its lines
    /// keep what they are indented beyond its closing quotes.
    fn begin_text(&mut self, at: usize) {
        let written = &self.text[self.parts[at].span.start..self.parts[at].span.end];

        if !written.ends_with("\"\"\"") {
            self.texts.push(Text { margin: None });
            self.go_on_with_text(at);

            return;
        }

        let before = self.margin(at);
        let after = self.innermost().line + STEP;

        self.texts.push(Text { margin: Some((before, after)) });
        self.go_on_with_text(at);
    }

    /// How far the closing quotes of a long string are indented.
    fn margin(&self, start: usize) -> usize {
        let mut inside = 0_usize;

        for part in &self.parts[start + 1..] {
            match part.kind {
                Kind::Token(TokenKind::TextStart) => inside += 1,

                Kind::Token(TokenKind::TextEnd) if inside == 0 => {
                    let line = self.text[..part.span.start].rfind('\n').map_or(0, |end| end + 1);

                    return part.span.start - line;
                }

                Kind::Token(TokenKind::TextEnd) => inside -= 1,

                _ => {}
            }
        }

        0
    }

    /// Writes the characters of a string from the end of a part to its next brace or its end.
    fn go_on_with_text(&mut self, at: usize) {
        let end = self.parts[at + 1..]
            .iter()
            .find(|part| {
                matches!(part.kind, Kind::Token(TokenKind::InterpolationStart | TokenKind::TextEnd))
            })
            .map_or(self.text.len(), |part| part.span.start);

        let written = &self.text[self.parts[at].span.end..end];
        let begins = self.parts[at].kind == Kind::Token(TokenKind::TextStart);

        let Some(Text { margin: Some((before, after)) }) = self.texts.last().copied() else {
            self.out.push_str(written);

            return;
        };

        let mut lines = written.split('\n').enumerate().peekable();

        while let Some((index, line)) = lines.next() {
            let is_last = lines.peek().is_none();
            let line = if is_last { line } else { line.trim_end_matches('\r') };

            if index == 0 {
                // After the opening quotes there is only space.
                self.out.push_str(if begins { "" } else { line });

                continue;
            }

            let blank = line.bytes().take(before).take_while(|b| matches!(b, b' ' | b'\t'));
            let line = &line[blank.count()..];

            self.out.push('\n');

            if is_last || !line.is_empty() {
                self.out.extend(std::iter::repeat_n(' ', after));
            }

            self.out.push_str(line);
        }
    }

    /// Writes the braces and the end of a string. Its characters were written with what is before.
    fn text_part(&mut self, at: usize) {
        let part = &self.parts[at];

        match part.kind {
            Kind::Token(TokenKind::InterpolationStart) => {
                self.out.push('{');

                // In a long string, the code is indented with the lines around it.
                let margin = self.texts.last().and_then(|text| text.margin);
                let indent = margin.map_or(self.innermost().line, |(_, after)| after);

                self.open(indent, Holds::Values);
                self.signs = false;
            }

            Kind::Token(TokenKind::TextEnd) => {
                self.out.push_str(&self.text[part.span.start..part.span.end]);
                self.texts.pop();
                self.token_end = self.out.len();
                self.signs = false;
            }

            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum GoesOn {
    /// Next to an operator.
    Operation,
    Value,
}

fn is_operator(symbol: Symbol) -> bool {
    matches!(
        symbol,
        Symbol::EqualEqual
            | Symbol::NotEqual
            | Symbol::LessEqual
            | Symbol::GreaterEqual
            | Symbol::Less
            | Symbol::Greater
            | Symbol::Plus
            | Symbol::Minus
            | Symbol::Star
            | Symbol::Slash
            | Symbol::Percent
    )
}

/// Puts the tokens and comments of a file in their order, with what the parser knows about them.
fn parts(source: &Source, parsed: &Parsed) -> Vec<Part> {
    let tokens = lex(source).tokens;

    let mut parts = Vec::with_capacity(tokens.len() + parsed.comments.len());
    let mut comments = parsed.comments.iter().copied().peekable();
    let mut marks = parsed.marks.iter().copied().peekable();

    let plain = |kind: Kind, span: Span| Part {
        kind,
        span,
        joins: false,
        ends_list: false,
        begins_body: false,
        token_before: None,
        token_after: 0,
        ends_line: false,
    };

    for Token { kind, span, .. } in tokens {
        while let Some(comment) = comments.next_if(|comment| comment.start < span.start) {
            parts.push(plain(Kind::Comment, comment));
        }

        let mut part = plain(Kind::Token(kind), span);
        let mut rest = None;

        while let Some((_, mark)) = marks.next_if(|(at, _)| *at == span.start) {
            match mark {
                Mark::Joins => part.joins = true,
                Mark::EndsList => part.ends_list = true,
                Mark::Body => part.begins_body = true,
                Mark::Angle if part.kind.is(Symbol::Less) => part.kind = Kind::OpenAngle,

                Mark::Angle => {
                    // In `List<Int>=` the last two symbols only look like one.
                    if part.kind.is(Symbol::GreaterEqual) {
                        part.span.end -= 1;

                        rest = Some(plain(
                            Kind::Token(TokenKind::Symbol(Symbol::Equal)),
                            Span::new(span.end - 1, span.end),
                        ));
                    }

                    part.kind = Kind::CloseAngle;
                    part.ends_list = true;
                }
            }
        }

        parts.push(part);
        parts.extend(rest);
    }

    link(source.text(), &mut parts);

    parts
}

/// Finds the tokens around each part once, because a file can be one long row of comments.
fn link(text: &str, parts: &mut [Part]) {
    let mut before = None;
    let mut after = parts.len() - 1;
    let mut after_ends_line = false;
    let mut after_start = text.len();

    for (at, part) in parts.iter_mut().enumerate() {
        part.token_before = before;

        if part.kind != Kind::Comment {
            before = Some(at);
        }
    }

    for (at, part) in parts.iter_mut().enumerate().rev() {
        let gap = &text[part.span.end..after_start.max(part.span.end)];

        // Between two comments a line has always ended.
        after_ends_line |= gap.contains('\n');
        after_start = part.span.start;

        part.token_after = after;
        part.ends_line = after_ends_line;

        if part.kind != Kind::Comment {
            after = at;
            after_ends_line = false;
        }
    }
}
