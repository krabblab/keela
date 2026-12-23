use super::{Failed, Parser, Result};
use crate::token::{Keyword, Symbol, TokenKind};
use crate::{Code, Diagnostic};

use crate::tree::{
    Binding, Block, Enum, Field, File, Function, Item, ItemKind, Label, Record, Slot,
};

impl Parser {
    pub(super) fn file(&mut self) -> File {
        let mut file = File::default();

        while self.token().kind != TokenKind::End {
            let start = self.at;
            self.entry_at = start;

            let result = self.item().and_then(|item| {
                let ended = self.token().starts_line || self.token().kind == TokenKind::End;

                if ended { Ok(item) } else { Err(self.expected("a new line")) }
            });

            match result {
                Ok(item) => file.items.push(item),

                Err(Failed) => {
                    self.recover(start);

                    // At the top there is nothing left to close.
                    if self.is(Symbol::CloseBrace) {
                        let error = Diagnostic::new(
                            Code::Brace,
                            self.token().span,
                            "this `}` closes nothing",
                        );

                        self.report(error.with_help("Remove it"));
                        self.advance();
                    }
                }
            }
        }

        file
    }

    fn item(&mut self) -> Result<Item> {
        let start = self.token().span;
        let public = self.eat_word(Keyword::Pub);

        let kind = match self.token().kind {
            TokenKind::Keyword(Keyword::Use) if !public => self.import()?,

            TokenKind::Keyword(Keyword::Const) => {
                self.advance();
                ItemKind::Const(self.binding()?)
            }

            TokenKind::Keyword(Keyword::Fn) => ItemKind::Function(self.function()?),
            TokenKind::Keyword(Keyword::Record) => ItemKind::Record(self.record()?),
            TokenKind::Keyword(Keyword::Enum) => ItemKind::Enum(self.choices()?),

            TokenKind::Name(_) if self.begins_block() => ItemKind::Block(self.block()?),

            TokenKind::Keyword(Keyword::Use) => {
                let error =
                    Diagnostic::new(Code::Misplaced, start, "`pub` cannot stand before `use`");

                return Err(self.report(error.with_help("Others import it from its own file")));
            }

            TokenKind::Keyword(Keyword::Var) => {
                let error = Diagnostic::new(
                    Code::Misplaced,
                    self.token().span,
                    "nothing at the top of a file can change, so `var` stands only in functions",
                );

                return Err(self.report(error.with_help("Write `const`")));
            }

            TokenKind::Symbol(Symbol::CloseBrace) => return Err(Failed),

            _ => {
                return Err(self.expected_with_help(
                    "a declaration",
                    "Statements go inside `fn main() { ... }`",
                ));
            }
        };

        Ok(Item { public, kind, span: self.since(start) })
    }

    fn import(&mut self) -> Result<ItemKind> {
        self.advance();

        let mut path = vec![self.name("the name of a file or folder")?];

        while self.eat(Symbol::Dot) {
            // Nothing is inside of a type, so one ends the path.
            if matches!(self.token().kind, TokenKind::TypeName(_)) {
                path.push(self.type_name()?);
                break;
            }

            path.push(self.name("the name of something in it")?);
        }

        Ok(ItemKind::Use(path))
    }

    /// Reads `name: Type = value`, after `const` or `var`.
    pub(super) fn binding(&mut self) -> Result<Binding> {
        let name = self.name("the name of a value")?;
        let annotation = if self.eat(Symbol::Colon) { Some(self.type_of()?) } else { None };

        self.expect(Symbol::Equal)?;

        Ok(Binding { name, annotation, value: self.expression()? })
    }

    fn function(&mut self) -> Result<Function> {
        let word = self.at;

        self.advance();

        let name = self.name("the name of a function")?;

        self.expect(Symbol::OpenParen)?;

        let parameters = self.separated(Symbol::CloseParen, |parser| parser.slot("a parameter"))?;
        let returns = if self.eat(Symbol::Arrow) { Some(self.type_of()?) } else { None };

        Ok(Function { name, parameters, returns, body: self.body_of(word)? })
    }

    fn record(&mut self) -> Result<Record> {
        self.advance();

        let name = self.type_name()?;
        let (fields, _) = self.braced(|parser| parser.slot("a field"))?;

        Ok(Record { name, fields })
    }

    fn choices(&mut self) -> Result<Enum> {
        self.advance();

        let name = self.type_name()?;
        let (values, _) = self.braced(|parser| parser.name("a value of an enum"))?;

        Ok(Enum { name, values })
    }

    fn slot(&mut self, what: &str) -> Result<Slot> {
        let name = self.name(what)?;

        if !self.eat(Symbol::Colon) {
            let help = format!("Give it a type, as in `{}: String`", name.text);

            return Err(self.expected_with_help("`:`", &help));
        }

        let annotation = self.type_of()?;
        let default = if self.eat(Symbol::Equal) { Some(self.expression()?) } else { None };

        Ok(Slot { name, annotation, default })
    }

    /// Whether a name is the kind of a block: `allow {`, `agent reviewer {`, or `agent "x" {`.
    fn begins_block(&self) -> bool {
        self.is_after(1, Symbol::OpenBrace) || self.begins_labeled_block()
    }

    pub(super) fn begins_labeled_block(&self) -> bool {
        let label = self.token_after(1);

        if label.starts_line {
            return false;
        }

        match label.kind {
            // `Reviewer {` and `code-reviewer {` begin one too, whose name is wrong.
            TokenKind::Name(_) | TokenKind::TypeName(_) => {
                self.is_after(2, Symbol::OpenBrace) || self.is_after(2, Symbol::Minus)
            }

            TokenKind::TextStart => {
                let mut inside = 0_usize;

                // A label is short, so looking for its end costs little.
                for (count, token) in self.tokens[self.at + 1..].iter().enumerate() {
                    match token.kind {
                        TokenKind::TextStart => inside += 1,

                        TokenKind::TextEnd if inside == 1 => {
                            return self.is_after(count + 2, Symbol::OpenBrace);
                        }

                        TokenKind::TextEnd => inside -= 1,
                        TokenKind::End => return false,

                        _ => {}
                    }
                }

                false
            }

            _ => false,
        }
    }

    pub(super) fn block(&mut self) -> Result<Block> {
        let kind = self.name("the kind of a block")?;
        let start = kind.span;

        let label = match self.token().kind {
            TokenKind::Name(_) | TokenKind::TypeName(_) => {
                let name = self.name("the name of a block")?;

                if self.is(Symbol::Minus) {
                    let help =
                        format!("Write `{}_...`, or put the whole name in quotes", name.text);

                    return Err(self.expected_with_help("`{`", &help));
                }

                Some(Label::Name(name))
            }

            TokenKind::TextStart => Some(Label::Text(self.text()?)),
            _ => None,
        };

        let fields = self.fields()?;

        Ok(Block { kind, label, fields, span: self.since(start) })
    }

    pub(super) fn fields(&mut self) -> Result<Vec<Field>> {
        self.braced(Self::field).map(|(fields, _)| fields)
    }

    fn field(&mut self) -> Result<Field> {
        if matches!(self.token().kind, TokenKind::Name(_)) && self.begins_block() {
            return self.block().map(Field::Block);
        }

        let name = self.field_name()?;

        if self.is(Symbol::Colon) {
            let error = Diagnostic::new(
                Code::Misplaced,
                self.token().span,
                format!("a colon comes before a type, and `{}` takes a value", name.text),
            );

            return Err(self.report(error.with_help(format!("Write `{} = ...`", name.text))));
        }

        self.expect(Symbol::Equal)?;

        Ok(Field::Value(name, self.expression()?))
    }
}
