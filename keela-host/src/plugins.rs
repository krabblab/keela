//! Asks target plugins, each a program of its own.
//!
//! A plugin has the rights of the user who installed it. So this holds nobody back who means harm: it
//! keeps a broken plugin from blocking Keela, and from having anything written that nobody may.

use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use keela_target::{
    Answer, Answered, Asked, Block, Call, Description, Envelope, Existing, Export,
    MAX_MESSAGE_BYTES, Outcome, PROTOCOL, Proposal, Question, Reply, Scope, Task, Versions,
};

use crate::keys::Keys;
use crate::process::{Ended, Limits, Running, Unended};
use crate::stop::printable;

/// How long an answer can take.
const PATIENCE: Duration = Duration::from_secs(30);

/// How much of what it says beside its answer is kept for an error.
const MAX_SAID_BYTES: usize = 2_000;

/// How many characters of a text an error shows.
const MAX_SHOWN: usize = 500;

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
    /// What no error may show, because the agent whose output it reads got it.
    keys: Keys,
}

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("it cannot be started: {0}")]
    Start(#[from] std::io::Error),
    #[error("it gave no answer in {} seconds", .0.as_secs())]
    Slow(Duration),
    #[error("its answer is longer than {MAX_MESSAGE_BYTES} bytes")]
    Long,
    #[error("what it has to read is longer than {MAX_MESSAGE_BYTES} bytes")]
    Large,
    #[error("it ended without an answer{0}")]
    Ended(String),
    #[error("its answer cannot be read: {0}")]
    Unreadable(String),
    #[error("it speaks {}, and this Keela speaks version {PROTOCOL} of the protocol. {}", versions(.0), help(.0))]
    Version(Vec<u32>),
    #[error(
        "it answers in version {0} of the protocol, although it was asked in version {PROTOCOL}"
    )]
    Foreign(u32),
    #[error("it answers another question")]
    Other,
    #[error("it says: {0}")]
    Failed(String),
    #[error("{}", .0.join(", and "))]
    Wrong(Vec<String>),
}

impl Plugin {
    pub fn new(program: impl Into<PathBuf>, arguments: Vec<String>) -> Self {
        Self {
            program: program.into(),
            arguments,
            folder: None,
            patience: PATIENCE,
            keys: Keys::default(),
        }
    }

    /// Lets it run in a folder that it takes for its home, to see what it does there.
    pub fn in_folder(self, folder: PathBuf) -> Self {
        Self { folder: Some(folder), ..self }
    }

    pub fn with_patience(self, patience: Duration) -> Self {
        Self { patience, ..self }
    }

    pub(crate) fn without_keys(self, keys: Keys) -> Self {
        Self { keys, ..self }
    }

    /// # Errors
    ///
    /// Fails when it gives no answer, or one that breaks the protocol.
    pub fn describe(&self) -> Result<Description, PluginError> {
        let Answer::Description(description) = self.ask(Question::Describe)? else {
            return Err(PluginError::Other);
        };

        self.right(&description.mistakes())?;

        Ok(*description)
    }

    /// Turns files that are there into blocks.
    ///
    /// # Errors
    ///
    /// Fails when it gives no answer, or one that breaks the protocol.
    pub fn export(
        &self,
        description: &Description,
        scope: Scope,
        files: Vec<Existing>,
    ) -> Result<Export, PluginError> {
        match self.ask(Question::Export { scope, files })? {
            Answer::Export(export) => {
                self.right(&description.mistakes_in_export(&export))?;

                Ok(export)
            }

            _ => Err(PluginError::Other),
        }
    }

    /// Asks which files and entries make a setup, and what is left to a person.
    ///
    /// # Errors
    ///
    /// Fails when it gives no answer, or proposes something outside of the target's own places, or a command that
    /// nobody should copy.
    pub fn write(
        &self,
        description: &Description,
        scope: Scope,
        blocks: &[Block],
    ) -> Result<Proposal, PluginError> {
        let question = Question::Write { scope, blocks: blocks.to_vec() };

        let Answer::Write(proposal) = self.ask(question)? else {
            return Err(PluginError::Other);
        };

        self.right(&description.mistakes_in(scope, &proposal.outputs))?;
        self.right(&description.mistakes_in_commands(&proposal))?;

        Ok(proposal)
    }

    /// Asks how the agent is started to do something. It starts nothing.
    ///
    /// # Errors
    ///
    /// Fails when it gives no answer, or one that shows the task to others, reaches out of its folder, or is too
    /// large.
    pub fn call(&self, description: &Description, task: &Task) -> Result<Call, PluginError> {
        let Answer::Ask(call) = self.ask(Question::Ask(task.clone()))? else {
            return Err(PluginError::Other);
        };

        self.right(&description.mistakes_in_call(task, &call))?;

        Ok(call)
    }

    /// Asks what the agent answered, from what it wrote.
    ///
    /// # Errors
    ///
    /// Fails when the agent failed or gave no answer, or the plugin gives none, one that is too long, or one that is
    /// no JSON after a schema.
    pub fn reply(&self, outcome: Outcome) -> Result<Reply, PluginError> {
        let Outcome { status, has_schema, .. } = outcome;

        let Answer::Answer(reply) = self.ask(Question::Answer(outcome))? else {
            return Err(PluginError::Other);
        };

        self.right(&reply.mistakes(status, has_schema))?;

        Ok(reply)
    }

    fn ask(&self, ask: Question) -> Result<Answer, PluginError> {
        let question = serde_json::to_vec(&Asked::new(ask))
            .map_err(|error| PluginError::Unreadable(error.to_string()))?;

        // What nobody can see takes six times as much in JSON, so only this says how much it is.
        if question.len() > MAX_MESSAGE_BYTES {
            return Err(PluginError::Large);
        }

        self.answer_to(question)
    }

    /// Sends one line, and reads what comes back.
    pub(crate) fn answer_to(&self, mut question: Vec<u8>) -> Result<Answer, PluginError> {
        question.push(b'\n');

        let answer = self.run(question)?;

        let Envelope { protocol } =
            serde_json::from_slice(&answer).map_err(|error| self.unreadable(&error))?;

        // This answer is the same in every version.
        if let Ok(Versions { answer }) = serde_json::from_slice(&answer) {
            return Err(PluginError::Version(answer.speaks));
        }

        if protocol != PROTOCOL {
            return Err(PluginError::Foreign(protocol));
        }

        match serde_json::from_slice::<Answered>(&answer)
            .map_err(|error| self.unreadable(&error))?
            .answer
        {
            Answer::Failed(why) => Err(PluginError::Failed(self.short(&why))),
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

        // Whoever ends Keela ends it too.
        crate::group::watch();

        let limits = Limits {
            until: Instant::now() + self.patience,
            most_memory: None,
            most_output: MAX_MESSAGE_BYTES,
            most_said: MAX_SAID_BYTES,
            keeps_end: false,
        };

        let ended = Running::start_with(&mut command, question, None)?.finish(&limits, || true);

        let Ended { status, output: answer, said } = ended.map_err(|error| match error {
            Unended::Slow | Unended::Large | Unended::Refused => PluginError::Slow(self.patience),
            Unended::Long => PluginError::Long,
            Unended::Lost(error) => PluginError::Start(error),
        })?;

        if status.success() {
            return if answer.is_empty() {
                Err(PluginError::Ended(String::new()))
            } else {
                Ok(answer)
            };
        }

        // It can say why it failed, and then end like a program that did.
        if let Ok(Answered { answer: Answer::Failed(why), .. }) = serde_json::from_slice(&answer) {
            return Err(PluginError::Failed(self.short(&why)));
        }

        // It can repeat everything that it read, and it can have been cut off.
        let is_cut = said.len() >= MAX_SAID_BYTES;
        let said = String::from_utf8_lossy(&said);

        let said = if is_cut { self.keys.without_at_end(&said) } else { said.into_owned() };

        let said = self.short(said.trim());
        let gap = if said.is_empty() { "" } else { ": " };

        Err(PluginError::Ended(format!(", with {status}{gap}{said}")))
    }

    /// A text of a plugin as it can be shown, without a key and without what would fill a screen.
    fn short(&self, text: &str) -> String {
        let text = self.keys.without(text);
        let mut shown: String = printable(&text.chars().take(MAX_SHOWN).collect::<String>());

        if text.chars().nth(MAX_SHOWN).is_some() {
            shown.push_str("...");
        }

        shown
    }

    fn unreadable(&self, error: &serde_json::Error) -> PluginError {
        PluginError::Unreadable(self.short(&error.to_string()))
    }

    fn right(&self, mistakes: &[String]) -> Result<(), PluginError> {
        if mistakes.is_empty() {
            return Ok(());
        }

        Err(PluginError::Wrong(mistakes.iter().map(|mistake| self.short(mistake)).collect()))
    }
}

fn versions(versions: &[u32]) -> String {
    const SHOWN: usize = 5;

    let shown: Vec<_> = versions.iter().take(SHOWN).map(u32::to_string).collect();

    match shown.len() {
        0 => "no version".to_owned(),
        1 => format!("version {}", shown[0]),
        _ => format!("versions {}", shown.join(", ")),
    }
}

fn help(versions: &[u32]) -> &'static str {
    if versions.iter().any(|version| *version > PROTOCOL) {
        "Update Keela"
    } else {
        "Update the plugin"
    }
}
