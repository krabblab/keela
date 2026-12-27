//! What a value can be.

use std::fmt;
use std::rc::Rc;

use crate::units::Measure;

/// Where a record or an enum is declared: the file, and its place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id {
    pub file: usize,
    pub item: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// Something with an error that was reported. It fits everywhere, so one mistake is told once.
    Invalid,
    /// Not known yet, such as the items of `[]`. What is around it decides.
    Open,
    /// Nothing goes on from here, as after `return`.
    Never,
    /// What a function gives that returns nothing.
    Nothing,

    Bool,
    Int,
    Decimal,
    /// A number with a unit, such as a duration or a sum of money.
    Amount(Measure),
    Text,
    /// Anything. It has no use until `as` has checked what it is.
    Any,
    /// Why something failed.
    Error,
    /// What came back from outside, with fields of its own.
    Answer(Answer),

    List(Rc<Type>),
    /// Its keys are strings.
    Map(Rc<Type>),
    Option(Rc<Type>),
    Result(Rc<Type>),

    Record(Id, Rc<str>),
    Enum(Id, Rc<str>),
    Block(Kind),
    /// One of a few words of the language, or the name of a target.
    Word(Words),
    /// A text that can hold secrets, whose values nobody knows here. Every String fits.
    Secret,
    Function(Rc<Signature>),
}

/// What a block with a name describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Agent,
    /// What a person works with directly, with everything that belongs to it.
    Setup,
    Skill,
    Hook,
    Mcp,
    /// Where people write to an agent, such as a chat.
    Channel,
    /// Work that begins by itself at some time.
    Schedule,
}

/// Words that stand by themselves wherever one of them is expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    Tool,
    Event,
    Target,
}

/// What the outside can answer with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// A command that ended.
    Finished,
    /// A host that was asked something.
    Reply,
}

/// What a function takes and gives.
#[derive(Debug, PartialEq)]
pub struct Signature {
    pub parameters: Vec<Type>,
    /// How many of them have no default.
    pub needed: usize,
    pub returns: Type,
}

impl Kind {
    pub const ALL: [Self; 7] = [
        Self::Agent,
        Self::Setup,
        Self::Skill,
        Self::Hook,
        Self::Mcp,
        Self::Channel,
        Self::Schedule,
    ];

    /// The word before the block.
    pub fn word(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Setup => "setup",
            Self::Skill => "skill",
            Self::Hook => "hook",
            Self::Mcp => "mcp",
            Self::Channel => "channel",
            Self::Schedule => "schedule",
        }
    }

    pub fn type_name(self) -> &'static str {
        match self {
            Self::Agent => "Agent",
            Self::Setup => "Setup",
            Self::Skill => "Skill",
            Self::Hook => "Hook",
            Self::Mcp => "Mcp",
            Self::Channel => "Channel",
            Self::Schedule => "Schedule",
        }
    }
}

impl Words {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Tool => "Tool",
            Self::Event => "Event",
            Self::Target => "Target",
        }
    }

    /// What one of them is, for people.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Event => "event",
            Self::Target => "target",
        }
    }
}

impl Answer {
    pub fn type_name(self) -> &'static str {
        match self {
            Self::Finished => "Finished",
            Self::Reply => "Reply",
        }
    }

    /// Its fields, in the order in which the runtime keeps them.
    pub fn fields(self) -> Vec<(&'static str, Type)> {
        match self {
            Self::Finished => {
                vec![("status", Type::Int), ("output", Type::Text), ("errors", Type::Text)]
            }

            Self::Reply => vec![
                ("status", Type::Int),
                ("headers", Type::map(Type::Text)),
                ("body", Type::Text),
            ],
        }
    }

    /// The place and the type of a field.
    pub fn field(self, name: &str) -> Option<(usize, Type)> {
        let mut fields = self.fields().into_iter().enumerate();

        fields.find(|(_, (known, _))| *known == name).map(|(index, (_, of))| (index, of))
    }
}

impl Type {
    pub fn list(of: Self) -> Self {
        Self::List(Rc::new(of))
    }

    pub fn map(of: Self) -> Self {
        Self::Map(Rc::new(of))
    }

    pub fn option(of: Self) -> Self {
        Self::Option(Rc::new(of))
    }

    pub fn result(of: Self) -> Self {
        Self::Result(Rc::new(of))
    }

    /// The type inside of a list, a map, an option, or a result.
    pub fn inside(&self) -> Option<&Self> {
        match self {
            Self::List(inner) | Self::Map(inner) | Self::Option(inner) | Self::Result(inner) => {
                Some(inner)
            }

            _ => None,
        }
    }

    fn with_inside(&self, inner: Self) -> Self {
        match self {
            Self::List(_) => Self::list(inner),
            Self::Map(_) => Self::map(inner),
            Self::Option(_) => Self::option(inner),
            Self::Result(_) => Self::result(inner),
            other => other.clone(),
        }
    }

    /// Whether this says nothing about what was expected, because of an earlier error or because
    /// nothing gets here.
    fn is_silent(&self) -> bool {
        matches!(self, Self::Invalid | Self::Open | Self::Never)
    }

    /// Whether nothing at all is known.
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Open | Self::Invalid)
    }

    /// Whether some part is not known. A list of what never ends says nothing about its values
    /// either.
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open | Self::Never) || self.inside().is_some_and(Self::is_open)
    }

    /// How many types are inside of each other.
    pub fn depth(&self) -> usize {
        std::iter::successors(Some(self), |outer| outer.inside()).count()
    }

    /// Whether it holds a result that nobody looked at.
    pub fn can_fail(&self) -> bool {
        matches!(self, Self::Result(_)) || self.inside().is_some_and(Self::can_fail)
    }

    /// Whether a function that returns this can end without a `return`.
    pub fn may_end(&self) -> bool {
        match self {
            Self::Nothing | Self::Invalid => true,
            Self::Result(inner) => **inner == Self::Nothing,
            _ => false,
        }
    }

    /// Whether `Any` would hide something in this that has to be looked at.
    fn hides(&self) -> bool {
        matches!(self, Self::Nothing | Self::Function(_) | Self::Result(_))
            || matches!(self, Self::Word(_) | Self::Secret)
            || self.inside().is_some_and(Self::hides)
    }

    /// The one type that two values share, if they do.
    pub fn join(&self, other: &Self) -> Option<Self> {
        // An error that was reported says more than a type that is not known, so it stays.
        if *self == Self::Invalid && other.is_silent() {
            return Some(Self::Invalid);
        }

        // Something can still come from what is not known, and nothing from what never ends.
        if *self == Self::Open && *other == Self::Never {
            return Some(Self::Open);
        }

        if self.is_silent() {
            return Some(other.clone());
        }

        if other.is_silent() {
            return Some(self.clone());
        }

        match (self, other) {
            (Self::Secret, Self::Text) | (Self::Text, Self::Secret) => Some(Self::Secret),

            (Self::List(a), Self::List(b))
            | (Self::Map(a), Self::Map(b))
            | (Self::Option(a), Self::Option(b))
            | (Self::Result(a), Self::Result(b)) => Some(self.with_inside(a.join(b)?)),

            _ => (self == other).then(|| self.clone()),
        }
    }

    /// Whether a secret would pass for a text that everybody can read.
    fn reveals(&self, expected: &Self) -> bool {
        match (self, expected) {
            (Self::Secret, Self::Text) => true,

            _ => match (self.inside(), expected.inside()) {
                (Some(own), Some(expected)) => own.reveals(expected),
                _ => false,
            },
        }
    }

    /// Whether a value of this type can stand where another one is expected.
    pub fn fits(&self, expected: &Self) -> bool {
        matches!(expected, Self::Any) && !self.hides()
            || self.join(expected).is_some() && !self.reveals(expected)
    }
}

impl fmt::Display for Type {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, inner) = match self {
            Self::Invalid | Self::Open | Self::Never => ("_", None),
            Self::Nothing => ("nothing", None),
            Self::Bool => ("Bool", None),
            Self::Int => ("Int", None),
            Self::Decimal => ("Decimal", None),
            Self::Amount(measure) => (measure.type_name(), None),
            Self::Text => ("String", None),
            Self::Any => ("Any", None),
            Self::Error => ("Error", None),
            Self::Answer(answer) => (answer.type_name(), None),
            Self::Record(_, name) | Self::Enum(_, name) => (name.as_ref(), None),
            Self::Block(kind) => (kind.type_name(), None),
            Self::Word(words) => (words.type_name(), None),
            Self::Secret => ("Secret", None),
            Self::Function(_) => ("a function", None),
            Self::List(inner) => ("List", Some(inner)),
            Self::Map(inner) => ("Map<String, ", Some(inner)),
            Self::Option(inner) => ("Option", Some(inner)),
            Self::Result(inner) if **inner == Self::Nothing => ("Result", None),
            Self::Result(inner) => ("Result", Some(inner)),
        };

        match inner {
            None => out.write_str(name),
            Some(inner) if matches!(self, Self::Map(_)) => write!(out, "{name}{inner}>"),
            Some(inner) => write!(out, "{name}<{inner}>"),
        }
    }
}
