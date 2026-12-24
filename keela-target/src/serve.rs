//! The side of a plugin that is the same for every target written in Rust.

use std::io::{self, Read, Write};

use crate::asks::{Call, Outcome, Reply, Task};
use crate::describe::Description;

use crate::protocol::{
    Answer, Answered, Asked, Envelope, Existing, Export, MAX_MESSAGE_BYTES, PROTOCOL, Proposal,
    Question, Scope,
};

use crate::setup::Block;

/// An agent, or a platform for them, that a plugin knows. It gets everything it needs with each
/// question, so it reads and writes no files itself.
pub trait Target {
    fn describe(&self) -> Description;

    /// Turns files that are there into blocks.
    ///
    /// # Errors
    ///
    /// Says for people why it cannot.
    fn export(&self, scope: Scope, files: &[Existing]) -> Result<Export, String>;

    /// Says which files and entries make a setup, and which commands are left to a person.
    ///
    /// # Errors
    ///
    /// Says for people why it cannot.
    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Proposal, String>;

    /// Says how the agent is started to do something. Only Keela starts it.
    ///
    /// # Errors
    ///
    /// Says for people why it cannot.
    fn ask(&self, _: &Task) -> Result<Call, String> {
        Err(UNASKED.to_owned())
    }

    /// Finds the answer in what the agent wrote.
    ///
    /// # Errors
    ///
    /// Says for people why there is none, such as what the agent itself says about it.
    fn answer(&self, _: &Outcome) -> Result<Reply, String> {
        Err(UNASKED.to_owned())
    }
}

/// For a target that only has files.
const UNASKED: &str = "this agent cannot be asked";

/// Answers one question.
///
/// # Errors
///
/// Fails when the question cannot be read or the answer cannot be written.
pub fn serve(target: &impl Target, question: impl Read, mut answer: impl Write) -> io::Result<()> {
    let mut asked = Vec::new();

    question.take(MAX_MESSAGE_BYTES as u64 + 1).read_to_end(&mut asked)?;

    let answered = Answered::new(answered(target, &asked));

    serde_json::to_writer(&mut answer, &answered)?;
    writeln!(answer)?;
    answer.flush()
}

fn answered(target: &impl Target, asked: &[u8]) -> Answer {
    if asked.len() > MAX_MESSAGE_BYTES {
        return Answer::Failed("the question is too long".to_owned());
    }

    // Only the version is sure to be there, so it comes before everything else.
    match serde_json::from_slice(asked) {
        Ok(Envelope { protocol: PROTOCOL }) => {}
        Ok(_) => return Answer::Speaks(vec![PROTOCOL]),
        Err(error) => return Answer::Failed(format!("this is no question: {error}")),
    }

    let question = match serde_json::from_slice::<Asked>(asked) {
        Ok(asked) => asked.ask,
        Err(error) => return Answer::Failed(format!("this question is not known: {error}")),
    };

    let answer = match question {
        Question::Describe => Ok(Answer::Description(Box::new(target.describe()))),
        Question::Export { scope, files } => target.export(scope, &files).map(Answer::Export),
        Question::Write { scope, blocks } => target.write(scope, &blocks).map(Answer::Write),
        Question::Ask(task) => target.ask(&task).map(Answer::Ask),
        Question::Answer(outcome) => target.answer(&outcome).map(Answer::Answer),
    };

    answer.unwrap_or_else(Answer::Failed)
}
