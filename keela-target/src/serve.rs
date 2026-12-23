//! The side of a plugin that is the same for every target written in Rust.

use std::io::{self, Read, Write};

use crate::describe::Description;

use crate::protocol::{
    Answer, Answered, Asked, Envelope, Existing, Export, MAX_MESSAGE_BYTES, Message, Output,
    PROTOCOL, Question, Scope,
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

    /// Says which files and entries make a setup.
    ///
    /// # Errors
    ///
    /// Says for people why it cannot.
    fn write(&self, scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String>;
}

/// Answers one question.
///
/// # Errors
///
/// Fails when the question cannot be read or the answer cannot be written.
pub fn serve(target: &impl Target, question: impl Read, mut answer: impl Write) -> io::Result<()> {
    let mut asked = Vec::new();

    question.take(MAX_MESSAGE_BYTES as u64 + 1).read_to_end(&mut asked)?;

    let answered = Answered { answer: answered(target, &asked) };

    serde_json::to_writer(&mut answer, &Message::new(answered))?;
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

    let question = match serde_json::from_slice::<Message<Asked>>(asked) {
        Ok(message) => message.content.ask,
        Err(error) => return Answer::Failed(format!("this question is not known: {error}")),
    };

    let answer = match question {
        Question::Describe => Ok(Answer::Description(target.describe())),
        Question::Export { scope, files } => target.export(scope, &files).map(Answer::Export),
        Question::Write { scope, blocks } => target.write(scope, &blocks).map(Answer::Write),
    };

    answer.unwrap_or_else(Answer::Failed)
}
