//! Why a program ended before its time.

use std::fmt;

use wasmtime::{Trap, WasmBacktrace};

use crate::image::Image;

/// A program that had to stop, with the place in its source if there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub why: Why,
    /// The number of a mark in the image.
    pub mark: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// `main` passed a failure on.
    Failed {
        message: String,
        place: String,
    },
    DividedByZero,
    /// A number has no place in its type.
    TooLarge,
    /// A Decimal would have to be rounded.
    TooManyDigits,
    TooManySteps,
    /// With the limit in bytes.
    TooMuchMemory(usize),
    TooDeep,
    TooManyCalls,
    /// Nobody reads what the program prints any more, as with `head`.
    Unread,
    Output(String),
    /// Another round stopped the program, and its reason is the one that counts.
    Interrupted,
    /// A mistake of Keela.
    Internal(String),
}

impl Why {
    /// What went wrong, for people.
    pub fn message(&self) -> String {
        match self {
            Self::Failed { message, .. } => message.clone(),
            Self::DividedByZero => "this divides by zero".to_owned(),
            Self::TooLarge => "this number is too large for its type".to_owned(),
            Self::TooManyDigits => "this Decimal needs more than 28 digits".to_owned(),
            Self::TooManySteps => "working this out takes too many steps".to_owned(),

            Self::TooMuchMemory(limit) => {
                format!("this needs more than {} MB of memory", limit / 1_000_000)
            }

            Self::TooDeep => "too many values are inside of each other here".to_owned(),
            Self::TooManyCalls => "too many functions wait for each other here".to_owned(),
            Self::Unread => "nobody reads what this prints".to_owned(),
            Self::Output(cause) => format!("this cannot be printed: {cause}"),
            Self::Interrupted => "another round stopped the program".to_owned(),
            Self::Internal(cause) => format!("Keela made a mistake. Please report it: {cause}"),
        }
    }

    /// What to do about it.
    pub fn help(&self) -> Option<&'static str> {
        Some(match self {
            Self::DividedByZero => "Look for a zero before this, with `if`",
            Self::TooLarge => "Use smaller numbers",
            Self::TooManyDigits => "Use smaller numbers, or fewer digits behind the dot",
            Self::TooManySteps => "Look for a loop without an end, or do less here",
            Self::TooMuchMemory(_) => "Keep less at once",
            Self::TooDeep => "Keep the values next to each other, in a list",

            Self::TooManyCalls => {
                "Look for a function that calls itself without an end, or use a loop"
            }

            Self::Failed { .. }
            | Self::Unread
            | Self::Output(_)
            | Self::Interrupted
            | Self::Internal(_) => return None,
        })
    }
}

impl Stop {
    pub(crate) fn because(why: Why) -> wasmtime::Error {
        wasmtime::Error::new(Self { why, mark: None })
    }

    /// Finds out why the engine stopped, and where in the source that was.
    pub(crate) fn of(error: &wasmtime::Error, image: &Image) -> Self {
        let mut stop = match (error.downcast_ref::<Self>(), error.downcast_ref::<Trap>()) {
            (Some(stop), _) => stop.clone(),

            (None, Some(trap)) => {
                let why = match trap {
                    Trap::OutOfFuel => Why::TooManySteps,
                    Trap::StackOverflow => Why::TooManyCalls,
                    Trap::IntegerDivisionByZero => Why::DividedByZero,
                    Trap::IntegerOverflow => Why::TooLarge,
                    other => Why::Internal(other.to_string()),
                };

                Self { why, mark: None }
            }

            (None, None) => Self { why: Why::Internal(format!("{error:#}")), mark: None },
        };

        // A round of a parallel loop knows its place already.
        if stop.mark.is_none()
            && let Some(trace) = error.downcast_ref::<WasmBacktrace>()
        {
            let offsets = trace.frames().iter().filter_map(wasmtime::FrameInfo::module_offset);

            stop.mark = offsets.into_iter().find_map(|offset| image.mark_at(offset));
        }

        stop
    }

    /// The whole error in one line, as `main.keela:3:5: ...`.
    pub(crate) fn describe(&self, image: &Image) -> String {
        let place = match &self.why {
            Why::Failed { place, .. } => Some(place.clone()),
            _ => self.mark.and_then(|mark| image.place(mark)),
        };

        let place = place.map(|place| format!("{place}: ")).unwrap_or_default();
        let help = self.why.help().map(|help| format!(". {help}")).unwrap_or_default();

        format!("{place}{}{help}", self.why.message())
    }
}

/// Returns a text without what would move the cursor, change colors, or reorder letters: it comes
/// from files that nobody checked.
pub fn printable(text: &str) -> String {
    text.chars().map(|c| if is_hidden(c) { char::REPLACEMENT_CHARACTER } else { c }).collect()
}

/// Whether a character would show as nothing, or as something else than itself.
pub fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180e}' | '\u{3164}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

impl fmt::Display for Stop {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.why.message())
    }
}

impl std::error::Error for Stop {}
