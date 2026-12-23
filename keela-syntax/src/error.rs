use std::fmt;

use crate::Source;

/// A range of bytes in a source file.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl fmt::Debug for Span {
    /// With a plus sign, as in `{:+?}`, places are left out. Two trees that then look the same mean
    /// the same, however they are written.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if formatter.sign_plus() {
            return Ok(());
        }

        write!(formatter, "{}..{}", self.start, self.end)
    }
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// The range from the start of this one to the end of another.
    pub fn to(self, end: Span) -> Self {
        Self { start: self.start, end: end.end.max(self.start) }
    }
}

macro_rules! codes {
    ($($(#[$note:meta])* $variant:ident => $text:literal,)+) => {
        /// What kind of mistake an error is about. A code never changes its meaning, and one that is
        /// no longer used stays unused.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Code { $($(#[$note])* $variant,)+ }

        impl Code {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            pub fn text(self) -> &'static str {
                match self { $(Self::$variant => $text,)+ }
            }
        }
    };
}

codes! {
    // The files of a project.
    FileMissing => "K001",
    FileName => "K002",
    FileUnreadable => "K003",
    ProjectTooLarge => "K004",
    FileUnwritable => "K005",
    /// The formatter would change what a file means.
    Unformatted => "K006",

    // Reading a file.
    Unexpected => "K101",
    /// What other languages write.
    Foreign => "K102",
    Name => "K103",
    Number => "K104",
    EndlessText => "K105",
    Text => "K106",
    Brace => "K107",
    TooMuch => "K108",
    Order => "K109",
    Misplaced => "K110",

    // Names, and what they stand for.
    UnknownName => "K201",
    UnknownType => "K202",
    Taken => "K203",
    Import => "K204",
    FileCircle => "K205",
    Private => "K206",
    ValueCircle => "K207",
    EndlessRecord => "K208",
    NotAValue => "K209",

    // Types.
    Mismatch => "K301",
    Unclear => "K302",
    TypeArguments => "K303",
    NoField => "K304",
    NoFunction => "K305",
    Fields => "K306",
    Arguments => "K307",
    NotAFunction => "K308",
    Operands => "K309",
    Comparison => "K310",
    Unsuited => "K311",
    NumberRange => "K312",
    NoValue => "K313",
    Declaration => "K314",

    // Failures.
    Ignored => "K401",
    Pass => "K402",
    Fallback => "K403",
    HeldFailure => "K404",

    // The way through a program.
    Fixed => "K501",
    Leave => "K502",
    Unused => "K503",
    Unreachable => "K504",
    Uncovered => "K505",
    Pattern => "K506",

    // Blocks.
    BlockName => "K601",
    BlockKind => "K602",
    /// Something in `allow { ... }`.
    Permission => "K603",
    /// An agent, or what belongs to one, that would not work.
    Setup => "K604",

    // Working out values, before a program runs and while it does.
    Outside => "K701",
    Calculation => "K702",
    Endless => "K703",
    Memory => "K704",
    /// A program that ends itself.
    Failure => "K705",
    /// A program that has no beginning.
    Start => "K706",
}

impl Code {
    /// The page that explains this mistake, with an example and its fix.
    pub fn explanation(self) -> String {
        const PAGE: &str = "https://github.com/krabblab/keela/blob/main/keela-handbook/errors.md";

        format!("{PAGE}#{}", self.text().to_lowercase())
    }
}

/// A mistake in a source file, with its place and the way to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub span: Span,
    pub message: String,
    pub help: Option<String>,
    /// Whether its place can hold a secret, so that nobody may show the source there.
    pub is_private: bool,
}

impl Diagnostic {
    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self { code, span, message: message.into(), help: None, is_private: false }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn kept_private(mut self) -> Self {
        self.is_private = true;
        self
    }

    /// The error in one line, as `setup.keela:3:8: ...`.
    pub fn describe(&self, source: &Source) -> String {
        let place = source.position(self.span.start);
        let help = self.help.as_ref().map(|help| format!(". {help}")).unwrap_or_default();

        format!("{}:{place}: {}{help}", source.name(), self.message)
    }
}
