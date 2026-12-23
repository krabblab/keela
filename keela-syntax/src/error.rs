use crate::Source;

/// A range of bytes in a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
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

/// Something that is not Keela, with its place and the way to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub span: Span,
    pub message: String,
    pub help: Option<String>,
}

impl SyntaxError {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self { span, message: message.into(), help: None }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The error in one line, as `setup.keela:3:8: ...`.
    pub fn describe(&self, source: &Source) -> String {
        let place = source.position(self.span.start);
        let help = self.help.as_ref().map(|help| format!(". {help}")).unwrap_or_default();

        format!("{}:{place}: {}{help}", source.name(), self.message)
    }
}
