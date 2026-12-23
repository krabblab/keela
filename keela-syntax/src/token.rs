use crate::Span;

/// One token, and whether it is the first of its line, because a new line ends a statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub starts_line: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// A name that starts with a small letter: a value, a function, or a field.
    Name(String),
    /// A name that starts with a capital letter: a type.
    TypeName(String),
    Keyword(Keyword),
    /// Digits without their separators, such as `1000` or `2.50`.
    Number(String),

    /// A text is a start, then pieces and `{` expression `}` in any order, then an end.
    TextStart,
    TextPiece(String),
    InterpolationStart,
    InterpolationEnd,
    TextEnd,

    Symbol(Symbol),
    /// Something that already has an error, so nobody reports it twice.
    Invalid,
    End,
}

impl Token {
    /// Whether this ends a string that has no end in the file.
    pub(crate) fn never_came(&self) -> bool {
        self.kind == TokenKind::TextEnd && self.span.start == self.span.end
    }
}

macro_rules! spelled {
    ($(#[$note:meta])* $name:ident { $($variant:ident => $text:literal,)+ }) => {
        $(#[$note])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant,)+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            pub fn text(self) -> &'static str {
                match self { $(Self::$variant => $text,)+ }
            }
        }
    };
}

spelled! {
    /// Words with a fixed meaning. They can still name a field, as in `hook.for`.
    Keyword {
        And => "and",
        As => "as",
        Ask => "ask",
        Break => "break",
        Const => "const",
        Continue => "continue",
        Else => "else",
        Enum => "enum",
        False => "false",
        Fn => "fn",
        For => "for",
        If => "if",
        In => "in",
        Match => "match",
        None => "none",
        Not => "not",
        Or => "or",
        Parallel => "parallel",
        Pub => "pub",
        Record => "record",
        Return => "return",
        To => "to",
        True => "true",
        Use => "use",
        Var => "var",
        While => "while",
        With => "with",
    }
}

spelled! {
    /// Punctuation. A longer one stands before the one it starts with.
    Symbol {
        Arrow => "->",
        DoubleArrow => "=>",
        EqualEqual => "==",
        NotEqual => "!=",
        LessEqual => "<=",
        GreaterEqual => ">=",
        Less => "<",
        Greater => ">",
        Equal => "=",
        Plus => "+",
        Minus => "-",
        Star => "*",
        Slash => "/",
        Percent => "%",
        Dot => ".",
        Comma => ",",
        Colon => ":",
        Question => "?",
        OpenParen => "(",
        CloseParen => ")",
        OpenBracket => "[",
        CloseBracket => "]",
        OpenBrace => "{",
        CloseBrace => "}",
        Underscore => "_",
    }
}

impl TokenKind {
    /// How an error names this token.
    pub fn describe(&self) -> String {
        match self {
            Self::Name(name) | Self::TypeName(name) => format!("`{name}`"),
            Self::Keyword(keyword) => format!("`{}`", keyword.text()),
            Self::Number(number) => format!("`{number}`"),
            Self::Symbol(symbol) => format!("`{}`", symbol.text()),
            Self::InterpolationStart => "`{`".to_owned(),
            Self::InterpolationEnd => "`}`".to_owned(),
            Self::TextStart | Self::TextPiece(_) | Self::TextEnd => "a string".to_owned(),
            Self::Invalid => "something invalid".to_owned(),
            Self::End => "the end of the file".to_owned(),
        }
    }
}
