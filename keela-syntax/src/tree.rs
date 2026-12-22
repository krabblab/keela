//! The syntax tree. Every node knows its place, for errors, the formatter, and editors.

use crate::Span;

/// A name with its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub text: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct File {
    pub items: Vec<Item>,
}

/// Something at the top of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Whether other files can use it.
    pub public: bool,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    /// `use team.reviewer`
    Use(Vec<Name>),
    /// `const limit: Int = 5`
    Const(Binding),
    Function(Function),
    Record(Record),
    Enum(Enum),
    /// `agent reviewer { ... }`, or a block about the file itself, such as `allow { ... }`
    Block(Block),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub name: Name,
    pub annotation: Option<Type>,
    pub value: Expression,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: Name,
    pub parameters: Vec<Slot>,
    /// Without one, the function returns nothing.
    pub returns: Option<Type>,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub name: Name,
    pub fields: Vec<Slot>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    pub name: Name,
    pub values: Vec<Name>,
}

/// A parameter of a function or a field of a record: `retries: Int = 3`.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub name: Name,
    pub annotation: Type,
    pub default: Option<Expression>,
}

/// `Map<String, List<Int>>`
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub name: Name,
    pub arguments: Vec<Type>,
    pub span: Span,
}

/// Fields between braces after the kind of thing they describe.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// `agent`, `allow`, or the name of a target.
    pub kind: Name,
    pub label: Option<Label>,
    pub fields: Vec<Field>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Label {
    Name(Name),
    /// For a name that is worked out, as in `agent "{language}-reviewer"`.
    Text(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// `budget = 2.usd`
    Value(Name, Expression),
    /// `codex { ... }` inside of an agent
    Block(Block),
}

/// The statements between two braces.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub statements: Vec<Statement>,
    pub span: Span,
    /// The height of its tallest expression.
    pub height: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    Const(Binding),
    Var(Binding),
    /// `total = total + 1`, or `_ = f()` to ignore a result
    Assign(Target, Expression),
    Return(Option<Expression>),
    Break,
    Continue,
    While(Expression, Body),
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A variable, or a field inside of it.
    Path(Vec<Name>),
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
    /// How many levels of expressions are inside, counting this one. The parser keeps it small,
    /// so whoever walks the tree can use recursion.
    pub height: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// A value or a function.
    Name(String),
    /// A type, as in `Risk.high`.
    TypeName(String),
    Number(String),
    Bool(bool),
    None,
    Text(Vec<Piece>),
    List(Vec<Expression>),
    /// `{ "key" = value }`
    Map(Vec<(Expression, Expression)>),
    /// `Report { summary = "Fine" }`
    Record(Name, Vec<Field>),
    /// `agent "name" { ... }` where a value is expected
    Block(Box<Block>),
    /// Parentheses, which the formatter keeps.
    Group(Box<Expression>),

    Field(Box<Expression>, Name),
    Call(Box<Expression>, Vec<Expression>),
    /// `x?` hands a failure to the caller.
    Pass(Box<Expression>),
    As(Box<Expression>, Type),
    /// `reviewer with { budget = 5.usd }`
    With(Box<Expression>, Vec<Field>),
    /// `ask reviewer "Review this branch"`
    Ask(Box<Expression>, Box<Expression>),

    Unary(UnaryOperator, Box<Expression>),
    Binary(BinaryOperator, Box<Expression>, Box<Expression>),
    /// `read(path) else ""`
    Else(Box<Expression>, Fallback),
    /// `item => item.title`
    Lambda(Vec<Name>, Box<LambdaBody>),

    If(Vec<(Expression, Body)>, Option<Body>),
    Match(Box<Expression>, Vec<Arm>),
    For(Box<For>),

    /// What stands where an expression with an error was.
    Invalid,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String, Span),
    Value(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fallback {
    Value(Box<Expression>),
    /// `else error { ... }`, or `else { ... }` when what went wrong does not matter
    Body(Option<Name>, Body),
}

#[derive(Debug, Clone, PartialEq)]
pub enum LambdaBody {
    Value(Expression),
    Body(Body),
}

#[derive(Debug, Clone, PartialEq)]
pub struct For {
    /// `parallel for` runs its rounds at the same time.
    pub parallel: bool,
    pub item: Name,
    pub items: Expression,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arm {
    /// Any of these fits.
    pub patterns: Vec<Pattern>,
    pub body: Body,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    /// `_`
    Anything,
    /// `other` fits everything and gives it a name.
    Name(String),
    None,
    Bool(bool),
    /// With its sign.
    Number(String),
    Text(String),
    /// `Risk.high`
    Value(Name, Name),
    /// `some(report)`, `ok(report)`, `failed(error)`
    Inside(Name, Box<Pattern>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Not,
    Minus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    /// `1 to 3` includes both ends.
    To,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

impl ExpressionKind {
    /// The height of the tallest expression right inside this one.
    pub(crate) fn inner_height(&self) -> u16 {
        let tallest = |expressions: &[Expression]| {
            expressions.iter().map(|expression| expression.height).max().unwrap_or(0)
        };

        match self {
            Self::Name(_)
            | Self::TypeName(_)
            | Self::Number(_)
            | Self::Bool(_)
            | Self::None
            | Self::Invalid => 0,

            Self::Text(pieces) => pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Text(..) => 0,
                    Piece::Value(value) => value.height,
                })
                .max()
                .unwrap_or(0),

            Self::List(items) => tallest(items),

            Self::Map(entries) => {
                entries.iter().map(|(key, value)| key.height.max(value.height)).max().unwrap_or(0)
            }

            Self::Record(_, fields) => fields_height(fields),
            Self::Block(block) => block.height(),

            Self::Group(inner) | Self::Field(inner, _) | Self::Pass(inner) | Self::As(inner, _) => {
                inner.height
            }

            Self::Unary(_, inner) => inner.height,

            Self::Call(function, arguments) => function.height.max(tallest(arguments)),
            Self::With(inner, fields) => inner.height.max(fields_height(fields)),
            Self::Ask(left, right) | Self::Binary(_, left, right) => left.height.max(right.height),

            Self::Else(inner, fallback) => inner.height.max(match fallback {
                Fallback::Value(value) => value.height,
                Fallback::Body(_, body) => body.height,
            }),

            Self::Lambda(_, body) => match body.as_ref() {
                LambdaBody::Value(value) => value.height,
                LambdaBody::Body(body) => body.height,
            },

            Self::If(branches, last) => branches
                .iter()
                .map(|(condition, body)| condition.height.max(body.height))
                .chain(last.iter().map(|body| body.height))
                .max()
                .unwrap_or(0),

            Self::Match(value, arms) => {
                arms.iter().map(|arm| arm.body.height).fold(value.height, u16::max)
            }

            Self::For(each) => each.items.height.max(each.body.height),
        }
    }
}

impl StatementKind {
    pub(crate) fn height(&self) -> u16 {
        match self {
            Self::Const(binding) | Self::Var(binding) => binding.value.height,
            Self::Assign(_, value) | Self::Expression(value) => value.height,
            Self::Return(value) => value.as_ref().map_or(0, |value| value.height),
            Self::Break | Self::Continue => 0,
            Self::While(condition, body) => condition.height.max(body.height),
        }
    }
}

impl Block {
    fn height(&self) -> u16 {
        let label = match &self.label {
            Some(Label::Text(text)) => text.height,
            Some(Label::Name(_)) | None => 0,
        };

        label.max(fields_height(&self.fields))
    }
}

fn fields_height(fields: &[Field]) -> u16 {
    fields
        .iter()
        .map(|field| match field {
            Field::Value(_, value) => value.height,
            Field::Block(block) => block.height(),
        })
        .max()
        .unwrap_or(0)
}
