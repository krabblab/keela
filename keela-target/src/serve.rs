//! The side of a plugin that is the same for every target written in Rust.

use std::io::{self, Read, Write};

use crate::describe::Description;

use crate::protocol::{
    Answer, Answered, Asked, Envelope, Existing, Export, MAX_MESSAGE_BYTES, PROTOCOL, Proposal,
    Question, Scope,
};

use crate::refusal::Refused;
use crate::setup::Block;
use crate::takes::{Ran, Took};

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
    /// Says for people what it cannot write, and of which block that is.
    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Proposal, Refused>;

    /// Reads what a step of `takes` said, or the settings in a file.
    ///
    /// # Errors
    ///
    /// Says for people why the step failed, such as what the program itself says about it.
    fn took(&self, _: &Ran) -> Result<Took, String> {
        Err(UNTAKEN.to_owned())
    }
}

/// For a target whose files count as they are.
const UNTAKEN: &str = "nothing takes the file of a setup here";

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
        Question::Describe => Ok(Answer::Description(target.describe().into())),
        Question::Export { scope, files } => target.export(scope, &files).map(Answer::Export),

        Question::Write { scope, blocks } => match target.write(scope, &blocks) {
            Ok(proposal) => Ok(Answer::Write(proposal)),
            Err(Refused::Parts(parts)) => Ok(Answer::Refused(parts)),

            // A plugin that forgets the block still knows the field.
            Err(Refused::Whole { field: Some(field), why }) => Err(format!("`{field}`: {why}")),
            Err(Refused::Whole { field: None, why }) => Err(why),
        },

        Question::Took(ran) => target.took(&ran).map(Answer::Took),
    };

    answer.unwrap_or_else(Answer::Failed)
}
