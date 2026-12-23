//! Source files, tokens, and the syntax tree of Keela.
//!
//! This crate turns text into a tree and knows nothing about types, targets, or running code.

mod error;
mod lexer;
mod parser;
mod source;
mod token;
pub mod tree;

pub use error::{Span, SyntaxError};
pub use lexer::{Lexed, lex};
pub use parser::{MAX_DEPTH, MAX_HEIGHT, Parsed, parse};
pub use source::{MAX_SOURCE_BYTES, Position, Source, SourceError};
pub use token::{Keyword, Symbol, Token, TokenKind};
