//! A command that runs, and what comes out of it.

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::group::Group;

/// How much is read at once.
const PIECE_BYTES: usize = 64 * 1024;

/// How many pieces wait for the program, which counts them only when it takes them.
const WAITING: usize = 4;

/// How long a command gets to end by itself after it was asked to.
const PATIENCE: Duration = Duration::from_secs(2);

/// How long to wait for the rest of the output once the command has ended. Something that it started
/// can hold on to it, and got away from its group.
pub(crate) const REST: Duration = Duration::from_secs(1);

/// How often somebody looks at what a command does elsewhere.
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stream {
    Output,
    Errors,
}

#[derive(Debug)]
pub(crate) enum Event {
    Piece(Stream, Vec<u8>),
    /// Nothing more comes from one of both.
    Closed,
    Ended(io::Result<ExitStatus>),
}

/// How long and how much a command can go on.
#[derive(Debug)]
pub(crate) struct Limits {
    pub until: Instant,
    /// How many bytes of memory it can have. It is only for a command that began with the same limit.
    pub most_memory: Option<u64>,
    pub most_output: usize,
    /// How much is kept of what it says beside its output, and whether that is the end of it. The rest goes nowhere.
    pub most_said: usize,
    pub keeps_end: bool,
}

/// What came out of a command that ended.
#[derive(Debug)]
pub(crate) struct Ended {
    pub status: ExitStatus,
    pub output: Vec<u8>,
    pub said: Vec<u8>,
}

/// Why a command was stopped.
#[derive(Debug)]
pub(crate) enum Unended {
    Slow,
    Long,
    Large,
    /// Whoever started it wants no more of it.
    Refused,
    /// The system does not know how it ended.
    Lost(io::Error),
}

/// It stops when nobody holds this any more.
#[derive(Debug)]
pub(crate) struct Running {
    events: Receiver<Event>,
    group: Group,
    has_ended: bool,
}

impl Running {
    /// Starts a command without a shell. It has no input, so it cannot wait for one.
    pub fn start(command: &Path, arguments: &[&str], folder: &Path) -> io::Result<Self> {
        let mut command = Command::new(command);

        command.args(arguments).current_dir(folder).stdin(Stdio::null());

        Self::begin(&mut command, Vec::new(), None)
    }

    /// Starts a command that reads all of this, and then the end of its input.
    pub fn start_with(
        command: &mut Command,
        input: Vec<u8>,
        most_memory: Option<u64>,
    ) -> io::Result<Self> {
        Self::begin(command.stdin(Stdio::piped()), input, most_memory)
    }

    fn begin(command: &mut Command, input: Vec<u8>, most_memory: Option<u64>) -> io::Result<Self> {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());

        let (mut child, group) = Group::start(command, most_memory)?;
        let to_command = child.stdin.take();
        let (send, events) = sync_channel(WAITING);
        let (output, errors) = (child.stdout.take(), child.stderr.take());

        // From here on, an error stops the command on its way out.
        let running = Self { events, group: group.clone(), has_ended: false };

        // Whoever waits gives the number of the process back, so this comes first.
        let ended = send.clone();

        in_background(move || {
            let _ = ended.send(Event::Ended(group.wait(child)));
        })?;

        // It can write before it reads everything, so nobody may wait here. When it ends first, the rest
        // of its input is of no use.
        if let Some(mut to_command) = to_command {
            in_background(move || {
                let _ = to_command.write_all(&input);
            })?;
        }

        if let Some(output) = output {
            let send = send.clone();

            in_background(move || pass_on(output, Stream::Output, &send))?;
        }

        if let Some(errors) = errors {
            in_background(move || pass_on(errors, Stream::Errors, &send))?;
        }

        Ok(running)
    }

    /// What happens next, or nothing when the time is over.
    pub fn next(&mut self, until: Instant) -> Option<Event> {
        match self.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(event) => {
                self.has_ended |= matches!(event, Event::Ended(_));

                Some(event)
            }

            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None,
        }
    }

    /// Waits for the end and takes everything that comes out. A look at what it does elsewhere can stop it
    /// earlier.
    pub fn finish(
        mut self,
        limits: &Limits,
        mut is_fine: impl FnMut() -> bool,
    ) -> Result<Ended, Unended> {
        let (mut output, mut said) = (Vec::new(), Vec::new());
        let (mut open, mut status) = (2, None);
        let mut look = Instant::now() + BETWEEN_LOOKS;
        let mut until = limits.until;

        while open > 0 || status.is_none() {
            let event = self.next(until.min(look));
            let now = Instant::now();

            // One that never stops talking leaves no moment without an event.
            if now >= until && !matches!(event, Some(Event::Ended(_))) {
                if status.is_some() {
                    break;
                }

                return Err(Unended::Slow);
            }

            if now >= look {
                if !is_fine() {
                    return Err(Unended::Refused);
                }

                if limits.most_memory.is_some_and(|most| !self.group.is_within(most)) {
                    return Err(Unended::Large);
                }

                look = Instant::now() + BETWEEN_LOOKS;
            }

            match event {
                None => {}
                Some(Event::Closed) => open -= 1,

                Some(Event::Ended(ended)) => {
                    status = Some(ended.map_err(Unended::Lost)?);
                    until = now + REST;
                }

                Some(Event::Piece(Stream::Output, piece)) => {
                    if output.len() + piece.len() > limits.most_output {
                        return Err(Unended::Long);
                    }

                    output.extend(piece);
                }

                Some(Event::Piece(Stream::Errors, piece)) if limits.keeps_end => {
                    said.extend(piece);
                    said.drain(..said.len().saturating_sub(limits.most_said));
                }

                Some(Event::Piece(Stream::Errors, piece)) => {
                    let room = limits.most_said.saturating_sub(said.len());

                    said.extend(piece.into_iter().take(room));
                }
            }
        }

        // A fast one can be over before anybody looked.
        if !is_fine() {
            return Err(Unended::Refused);
        }

        let status = status.expect("the loop ends only with one");

        Ok(Ended { status, output, said })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if self.has_ended {
            return;
        }

        self.group.ask_to_stop();

        let until = Instant::now() + PATIENCE;

        // What it still says goes nowhere, but it could not end while nobody takes that.
        while !self.has_ended && Instant::now() < until && self.next(until).is_some() {}

        self.group.stop();
    }
}

fn in_background(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().spawn(work).map(drop)
}

fn pass_on(mut from: impl Read, stream: Stream, to: &SyncSender<Event>) {
    loop {
        let mut piece = vec![0; PIECE_BYTES];

        match from.read(&mut piece) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}

            Ok(0) | Err(_) => break,

            Ok(count) => {
                piece.truncate(count);

                if to.send(Event::Piece(stream, piece)).is_err() {
                    return;
                }
            }
        }
    }

    let _ = to.send(Event::Closed);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn finished(script: &str, time: Duration, keeps_end: bool) -> Result<Ended, Unended> {
        let limits = Limits {
            until: Instant::now() + time,
            most_memory: None,
            most_output: usize::MAX,
            most_said: 3,
            keeps_end,
        };

        let mut command = Command::new("/bin/sh");

        Running::start_with(command.args(["-c", script]), Vec::new(), None)
            .unwrap()
            .finish(&limits, || true)
    }

    #[test]
    fn the_start_or_the_end_of_an_error_is_kept() {
        for (keeps_end, wanted) in [(false, "one"), (true, "two")] {
            let ended = finished("printf 'one, two' >&2", Duration::from_secs(20), keeps_end);

            assert_eq!(ended.unwrap().said, wanted.as_bytes());
        }
    }

    #[test]
    fn a_command_that_never_stops_talking_has_a_limit_too() {
        let ended = finished("while :; do echo a; done", Duration::from_millis(300), true);

        assert!(matches!(ended, Err(Unended::Slow)), "{ended:?}");
    }

    /// Something that got away from its group can hold the output for as long as it wants.
    #[cfg(target_os = "linux")]
    #[test]
    fn nobody_waits_for_what_a_command_left_behind() {
        let start = Instant::now();
        let ended = finished("setsid sleep 8 & sleep 0.3; echo a", Duration::from_secs(20), true);

        assert_eq!(ended.unwrap().output, b"a\n");
        assert!(start.elapsed() < Duration::from_secs(6));
    }
}
