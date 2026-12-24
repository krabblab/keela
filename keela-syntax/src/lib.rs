//! Source files, tokens, and the syntax tree of Keela.
//!
//! This crate turns text into a tree and knows nothing about types, targets, or running code.

mod error;
mod format;
mod lexer;
mod parser;
mod source;
mod token;
pub mod tree;

pub use error::{Code, Diagnostic, Span};
pub use format::{FormatError, format};
pub use lexer::{Lexed, MAX_ERRORS, lex};
pub use parser::{MAX_DEPTH, MAX_HEIGHT, Parsed, parse};
pub use source::{MAX_SOURCE_BYTES, Position, Source, SourceError};
pub use token::{Keyword, Symbol, Token, TokenKind};

/// The edition of the language. A later one can read a program differently, so it has its own number.
pub const EDITION: u32 = 1;
