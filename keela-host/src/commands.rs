//! Running commands, within what a program may.

use std::io::{self, ErrorKind};
use std::process::ExitStatus;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use wasmtime::Linker;

use crate::amounts::{Amount, Measure};
use crate::files::{Attempt, cause, finish};
use crate::memory::Charge;
use crate::operations::MODULE;
use crate::permissions::Refusal;
use crate::process::{Event, Running, Stream};
use crate::state::{Host, Outcome, Ref, State, record, reserve, take, text, text_in, wrong};
use crate::stop::{Stop, Why, printable};
use crate::value::Value;

/// How long a command may take when the program does not say.
const USUAL_LIMIT: Amount =
    Amount { of: Measure::Duration, value: Decimal::from_parts(600, 0, 0, false, 0) };

/// How much a command may print, in each of its two ways.
const MOST_BYTES: usize = 10_000_000;

/// How long to wait for the rest of the output once the command has ended. Something that it started
/// can hold on to it, and got away from its group.
const REST: Duration = Duration::from_secs(1);

/// How often a command that runs looks whether another round stopped the program.
const LOOK: Duration = Duration::from_millis(50);

/// How many characters of what a command said stand in a message.
const MOST_SAID: usize = 300;

/// How a command ended.
struct Finished {
    status: i64,
    output: String,
    errors: String,
}

/// What a program gives to a command.
struct Call {
    command: String,
    arguments: Vec<String>,
    limit: Amount,

    /// For the arguments, which exist here and once more for the system.
    _charge: Charge,
}

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(
        MODULE,
        "commands_run",
        |mut host: Host<'_>, command: Ref, arguments: Ref, limit: Ref, place: Ref| {
            let call = Call::read(&mut host, command, arguments, limit)?;

            let output = match run(&mut host, &call)? {
                Ok(finished) => finished.output_of(&call.command),
                Err(problem) => Err(problem),
            };

            let output = match output {
                Ok(output) => Ok(Value::Text(text(&mut host, output)?)),
                Err(problem) => Err(problem),
            };

            finish(&mut host, output, place)
        },
    )?;

    linker.func_wrap(
        MODULE,
        "commands_attempt",
        |mut host: Host<'_>, command: Ref, arguments: Ref, limit: Ref, place: Ref| {
            let call = Call::read(&mut host, command, arguments, limit)?;

            let finished = match run(&mut host, &call)? {
                Ok(finished) => Ok(finished.into_value(&mut host)?),
                Err(problem) => Err(problem),
            };

            finish(&mut host, finished, place)
        },
    )?;

    Ok(())
}

impl Call {
    fn read(host: &mut Host<'_>, command: Ref, arguments: Ref, limit: Ref) -> Outcome<Self> {
        let arguments = take(host, arguments)?;

        // In a list, one text can stand many times without taking more. Here it does.
        let length: usize = match &arguments {
            Value::List(list) => list.of.each().map(|argument| length(&argument)).sum(),
            _ => 0,
        };

        let charge = reserve(host, 2 * length)?;

        let arguments = match arguments {
            Value::None => Vec::new(),

            Value::List(list) => {
                let texts = list.of.each().map(|item| match item {
                    Value::Text(text) => Ok(text.of.to_string()),
                    _ => Err(wrong("an argument that is no text")),
                });

                texts.collect::<Outcome<_>>()?
            }

            _ => return Err(wrong("arguments that are no list")),
        };

        let limit = match take(host, limit)? {
            Value::None => USUAL_LIMIT,
            Value::Amount(limit) => limit.of,
            _ => return Err(wrong("a time limit that is no duration")),
        };

        Ok(Self {
            command: text_in(host, command)?.of.to_string(),
            arguments,
            limit,
            _charge: charge,
        })
    }
}

/// How much an argument takes, also when it has no letters.
fn length(argument: &Value) -> usize {
    let text = if let Value::Text(text) = argument { text.of.len() } else { 0 };

    text + size_of::<String>()
}

impl Finished {
    /// What it printed, when it says that it worked.
    fn output_of(self, command: &str) -> Result<String, String> {
        if self.status == 0 {
            return Ok(self.output);
        }

        // The last line is where most commands say what went wrong.
        let said = self.errors.lines().map(str::trim).rfind(|line| !line.is_empty());

        let said = said.map(|said| {
            let short: String = said.chars().take(MOST_SAID).collect();

            format!(": {}", printable(&short))
        });

        Err(format!("`{command}` ended with status {}{}", self.status, said.unwrap_or_default()))
    }

    fn into_value(self, host: &mut Host<'_>) -> Outcome<Value> {
        // In the order of `Answer::fields` in keela-types.
        let fields = vec![
            Value::Int(self.status),
            Value::Text(text(host, self.output)?),
            Value::Text(text(host, self.errors)?),
        ];

        record(host, ANSWER, fields)
    }
}

/// No record of the program has this number.
const ANSWER: u32 = u32::MAX;

/// Runs a command to its end. What was given to it stays out of every message, because it can hold
/// something secret.
fn run(host: &mut Host<'_>, call: &Call) -> Attempt<Finished> {
    let Call { command, arguments, limit, .. } = call;

    let Some(time) = limit.value.to_f64().filter(|seconds| *seconds > 0.0) else {
        return Ok(Err(format!("cannot run `{command}` within {limit}. It needs some time")));
    };

    if host.data().shared.is_stopping.load(Ordering::Relaxed) {
        return Err(Stop::because(Why::Interrupted));
    }

    let started = match host.data().shared.reach.command(command) {
        Ok((path, folder)) => {
            let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();

            Running::start(path, &arguments, folder).map_err(Refusal::from)
        }

        Err(refusal) => Err(refusal),
    };

    let mut running = match started {
        Ok(running) => running,
        Err(refusal) => return Ok(Err(message_for(&refusal, command))),
    };

    // Nobody waits for centuries, and more has no place in the clock.
    let time = Duration::try_from_secs_f64(time).unwrap_or(Duration::MAX);
    let start = Instant::now();
    let mut until = start.checked_add(time).unwrap_or(start + Duration::from_secs(1 << 32));

    let mut kept = (Pieces::default(), Pieces::default());
    let mut open = 2;
    let mut ended: Option<ExitStatus> = None;

    while open > 0 || ended.is_none() {
        if host.data().shared.is_stopping.load(Ordering::Relaxed) {
            return Err(Stop::because(Why::Interrupted));
        }

        match running.next(until.min(Instant::now() + LOOK)) {
            Some(Event::Piece(stream, piece)) => {
                let kept = if stream == Stream::Output { &mut kept.0 } else { &mut kept.1 };

                if kept.length + piece.len() > MOST_BYTES {
                    return Ok(Err(format!(
                        "`{command}` printed more than {} MB, and was stopped",
                        MOST_BYTES / 1_000_000
                    )));
                }

                kept.add(host, piece)?;
            }

            Some(Event::Closed) => open -= 1,

            Some(Event::Ended(Ok(status))) => {
                ended = Some(status);
                until = Instant::now() + REST;
            }

            Some(Event::Ended(Err(error))) => return Ok(Err(message_for(&error.into(), command))),

            None if Instant::now() < until => {}

            None if ended.is_some() => break,

            None => {
                return Ok(Err(format!(
                    "`{command}` took longer than {limit}, and was stopped. It can get more time as the third value"
                )));
            }
        }
    }

    let Some(status) = ended.and_then(|status| status.code()) else {
        let signal = ended.and_then(|status| ended_by(&status)).unwrap_or_default();

        return Ok(Err(format!("`{command}` was ended by signal {signal}")));
    };

    let output = kept.0.whole(host)?;
    let errors = kept.1.whole(host)?;

    let Ok(output) = String::from_utf8(output) else {
        return Ok(Err(format!("cannot read what `{command}` printed: it is not text")));
    };

    // Each byte that is no text becomes a sign of three.
    let _charge = reserve(host, 3 * errors.len())?;
    let errors = String::from_utf8_lossy(&errors).into_owned();

    Ok(Ok(Finished { status: status.into(), output, errors }))
}

#[cfg(unix)]
fn ended_by(status: &ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(status)
}

/// Windows has a status for each end.
#[cfg(not(unix))]
fn ended_by(_: &ExitStatus) -> Option<i32> {
    None
}

/// What came out of a command so far.
#[derive(Default)]
struct Pieces {
    pieces: Vec<Vec<u8>>,
    charges: Vec<Charge>,
    length: usize,
}

impl Pieces {
    fn add(&mut self, host: &mut Host<'_>, piece: Vec<u8>) -> Outcome<()> {
        // Many short ones would take much more than they say.
        let piece = piece.into_boxed_slice().into_vec();

        self.charges.push(reserve(host, piece.len() + size_of::<(Vec<u8>, Charge)>())?);
        self.length += piece.len();
        self.pieces.push(piece);

        Ok(())
    }

    fn whole(self, host: &mut Host<'_>) -> Outcome<Vec<u8>> {
        let _charge = reserve(host, self.length)?;

        Ok(self.pieces.concat())
    }
}

fn message_for(refusal: &Refusal, command: &str) -> String {
    match refusal {
        // What comes behind the first word can be a secret, so nothing else of it is ever shown.
        Refusal::Forbidden(_) => match command.split_whitespace().next() {
            Some(first) if first != command => format!(
                "this program may not run `{first}` with something behind it. A command stands alone, and what it gets comes after it, as in `(\"{first}\", [\"...\"])`"
            ),

            _ => format!(
                "this program may not run `{command}`. Add it to `run = [...]` in the `allow` of its main file"
            ),
        },

        Refusal::Failed(error) => format!("cannot run `{command}`: {}", why(error)),
    }
}

fn why(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => "there is no such command here".to_owned(),
        ErrorKind::InvalidInput => "it cannot take what it is given".to_owned(),
        _ => cause(error),
    }
}
