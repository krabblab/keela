//! Asks target plugins, each a program of its own.
//!
//! A plugin has the rights of the user who installed it. So this holds nobody back who means harm: it
//! keeps a broken plugin from blocking Keela, and from having anything written that nobody may.

use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::{
    Answer, Answered, Asked, Block, Description, Envelope, Existing, Export, MAX_MESSAGE_BYTES,
    Message, Output, PROTOCOL, Question, Scope,
};

use crate::process::{Event, Running, Stream};
use crate::stop::printable;

/// How long an answer can take.
const PATIENCE: Duration = Duration::from_secs(30);

/// How much of what it says beside its answer is kept for an error.
const MAX_SAID_BYTES: usize = 2_000;

/// What a program needs to start on some system. Everything else in the environment stays here, because
/// it often holds keys.
const ENVIRONMENT: [&str; 10] = [
    "PATH",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "PATHEXT",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
];

/// A program that knows one target.
#[derive(Debug, Clone)]
pub struct Plugin {
    program: PathBuf,
    arguments: Vec<String>,
    /// The folder it runs in, which is also its home. Without one it has the home of the user.
    folder: Option<PathBuf>,
    patience: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("it cannot be started: {0}")]
    Start(#[from] std::io::Error),
    #[error("it gave no answer in {} seconds", .0.as_secs())]
    Slow(Duration),
    #[error("its answer is longer than {MAX_MESSAGE_BYTES} bytes")]
    Long,
    #[error("it ended without an answer{0}")]
    Ended(String),
    #[error("its answer cannot be read: {0}")]
    Unreadable(String),
    #[error("it speaks version {0} of the protocol, and this Keela speaks {PROTOCOL}. {1}")]
    Version(String, &'static str),
    #[error("it answers another question")]
    Other,
    #[error("it says: {0}")]
    Failed(String),
    #[error("{}", .0.join(", and "))]
    Wrong(Vec<String>),
}

impl Plugin {
    pub fn new(program: impl Into<PathBuf>, arguments: Vec<String>) -> Self {
        Self { program: program.into(), arguments, folder: None, patience: PATIENCE }
    }

    /// Lets it run in a folder that it takes for its home, to see what it does there.
    pub fn in_folder(self, folder: PathBuf) -> Self {
        Self { folder: Some(folder), ..self }
    }

    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    /// # Errors
    ///
    /// Fails when it gives no answer, or one that breaks the protocol.
    pub fn describe(&self) -> Result<Description, PluginError> {
        let Answer::Description(description) = self.ask(Question::Describe)? else {
            return Err(PluginError::Other);
        };

        right(description.mistakes())?;

        Ok(description)
    }

    /// Turns files that are there into blocks.
    ///
    /// # Errors
    ///
    /// Fails when it gives no answer, or one that breaks the protocol.
    pub fn export(&self, scope: Scope, files: Vec<Existing>) -> Result<Export, PluginError> {
        match self.ask(Question::Export { scope, files })? {
            Answer::Export(export) => Ok(export),
            _ => Err(PluginError::Other),
        }
    }

    /// Asks which files and entries make a setup.
    ///
    /// # Errors
    ///
    /// Fails when it gives no answer, or proposes something outside of the target's own places.
    pub fn write(
        &self,
        description: &Description,
        scope: Scope,
        blocks: &[Block],
    ) -> Result<Vec<Output>, PluginError> {
        let question = Question::Write { scope, blocks: blocks.to_vec() };

        let Answer::Write(outputs) = self.ask(question)? else {
            return Err(PluginError::Other);
        };

        right(description.mistakes_in(scope, &outputs))?;

        Ok(outputs)
    }

    fn ask(&self, ask: Question) -> Result<Answer, PluginError> {
        let question = serde_json::to_vec(&Message::new(Asked { ask }))
            .map_err(|error| PluginError::Unreadable(error.to_string()))?;

        self.answer_to(question)
    }

    /// Sends one line, and reads what comes back.
    pub(crate) fn answer_to(&self, mut question: Vec<u8>) -> Result<Answer, PluginError> {
        question.push(b'\n');

        let answer = self.run(question)?;

        let Envelope { protocol } = serde_json::from_slice(&answer).map_err(unreadable)?;

        if protocol != PROTOCOL {
            return Err(version(&[protocol]));
        }

        match serde_json::from_slice::<Message<Answered>>(&answer)
            .map_err(unreadable)?
            .content
            .answer
        {
            Answer::Failed(why) => Err(PluginError::Failed(printable(&why))),
            Answer::Speaks(versions) => Err(version(&versions)),
            answer => Ok(answer),
        }
    }

    fn run(&self, question: Vec<u8>) -> Result<Vec<u8>, PluginError> {
        let mut command = Command::new(&self.program);

        command.args(&self.arguments).env_clear();

        for name in ENVIRONMENT {
            if let Some(value) = env::var_os(name) {
                command.env(name, value);
            }
        }

        // It gets everything with the question, so it has nothing to look for where Keela runs.
        match &self.folder {
            Some(folder) => {
                command.current_dir(folder).env("HOME", folder).env("USERPROFILE", folder);
            }

            None => {
                command.current_dir(env::temp_dir());
            }
        }

        let until = Instant::now() + self.patience;
        let mut running = Running::start_with(&mut command, question)?;
        let (mut answer, mut said) = (Vec::new(), Vec::new());
        let (mut open, mut status) = (2, None);

        while open > 0 || status.is_none() {
            match running.next(until) {
                None => return Err(PluginError::Slow(self.patience)),
                Some(Event::Closed) => open -= 1,
                Some(Event::Ended(ended)) => status = Some(ended?),

                Some(Event::Piece(Stream::Output, piece)) => {
                    if answer.len() + piece.len() > MAX_MESSAGE_BYTES {
                        return Err(PluginError::Long);
                    }

                    answer.extend(piece);
                }

                Some(Event::Piece(Stream::Errors, piece)) => {
                    let room = MAX_SAID_BYTES.saturating_sub(said.len());

                    said.extend(piece.into_iter().take(room));
                }
            }
        }

        if !answer.is_empty() && status.is_some_and(|status| status.success()) {
            return Ok(answer);
        }

        let said = String::from_utf8_lossy(&said);
        let said = printable(said.trim());

        Err(PluginError::Ended(if said.is_empty() { String::new() } else { format!(": {said}") }))
    }
}

fn unreadable(error: serde_json::Error) -> PluginError {
    PluginError::Unreadable(printable(&error.to_string()))
}

fn right(mistakes: Vec<String>) -> Result<(), PluginError> {
    if mistakes.is_empty() { Ok(()) } else { Err(PluginError::Wrong(mistakes)) }
}

fn version(versions: &[u32]) -> PluginError {
    let help = if versions.iter().any(|version| *version > PROTOCOL) {
        "Update Keela"
    } else {
        "Update the plugin"
    };

    let versions: Vec<_> = versions.iter().map(u32::to_string).collect();

    PluginError::Version(versions.join(" and "), help)
}
