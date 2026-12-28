//! Collects what a plugin writes, where many blocks can ask for the same thing.

use crate::protocol::Output;
use crate::refusal::Refused;
use crate::values::shown;

/// The files and entries for a setup, each of them once.
#[derive(Debug, Default)]
pub struct Outputs(Vec<Output>);

impl Outputs {
    /// Adds something unless it is there already.
    ///
    /// # Errors
    ///
    /// Two different things in one place are a mistake in the setup.
    pub fn add(&mut self, output: Output) -> Result<(), Refused> {
        if self.0.contains(&output) {
            return Ok(());
        }

        let place = |output: &Output| match output {
            Output::Entry { path, key, .. } => Some((path.clone(), key.clone())),
            Output::File { path, .. } => Some((path.to_ascii_lowercase(), Vec::new())),
            Output::Item { .. } | Output::Section { .. } => None,
        };

        let wanted = place(&output);

        if wanted.is_some() && self.0.iter().any(|other| place(other) == wanted) {
            let what = match &output {
                Output::Entry { path, key, .. } => format!("`{}` in {path}", shown(&key.join("."))),
                output => output.path().to_owned(),
            };

            return Err(
                format!("the setup needs {what} in two different ways. Keep one of them").into()
            );
        }

        self.0.push(output);

        Ok(())
    }

    pub fn into_vec(self) -> Vec<Output> {
        self.0
    }
}
