//! Compares the agents that a program asks with what it may ask, and with what their targets hold.

use keela_syntax::{Code, Diagnostic, Span};
use keela_target::{Block, Description, Grant, Omission, Place, targets_of};
use keela_types::{Checked, Problem};

use crate::evaluate::{Setup, in_order};

/// How many agents a program can ask. Nobody reads about more before agreeing.
const MOST_AGENTS: usize = 50;

/// How many letters say what they may do. What is dangerous would scroll away in more.
const MOST_LETTERS: usize = 5_000;

/// Every agent that a program is known to ask, each with what it may do on the targets that it names.
pub type Grants = Vec<Vec<Grant>>;

impl Setup {
    /// What the agents may do that the program asks, and what their targets do not hold or have.
    ///
    /// # Errors
    ///
    /// Gives every mistake, such as an agent that the program may not ask.
    pub fn grants(&self, checked: &Checked<'_>) -> Result<(Grants, Vec<Omission>), Vec<Problem>> {
        let Some(first) = checked.asks().first() else {
            return Ok((Vec::new(), Vec::new()));
        };

        let allowed = &checked.permissions().ask;

        if allowed.is_empty() {
            return Err(vec![forbidden(
                *first,
                "this program may not ask an agent".to_owned(),
                "Add `ask = [...]` with the target of the agent to the `allow` of the main file"
                    .to_owned(),
            )]);
        }

        let mut grants: Grants = Vec::new();

        // The agent would work and cost money, and then every answer would fail.
        let mut problems: Vec<_> = checked
            .typed_asks()
            .iter()
            .map(|(file, span)| {
                let diagnostic = Diagnostic::new(
                    Code::Unsuited,
                    *span,
                    "an agent can only answer with a text for now",
                );

                let help = "Remove the `as`, and take what you need out of the text";

                Problem { file: *file, diagnostic: diagnostic.with_help(help) }
            })
            .collect();

        for (agent, place) in &self.agents {
            match self.granted(agent, *place, allowed, checked.project().targets()) {
                Ok(of_agent) if grants.contains(&of_agent) => {}
                Ok(of_agent) => grants.push(of_agent),
                Err(more) => problems.extend(more),
            }
        }

        if grants.len() > MOST_AGENTS {
            problems.push(forbidden(
                *first,
                format!(
                    "this program asks {} agents, and nobody reads about more than {MOST_AGENTS} before agreeing",
                    grants.len()
                ),
                "Ask fewer, or split the program".to_owned(),
            ));
        }

        // One that is only made while the program runs may do no more than one of these.
        if checked.has_other_agents() {
            let targets = checked.project().targets().iter();
            let used = targets.filter(|target| allowed.contains(&target.name));

            grants.extend(used.filter_map(Description::grant_for_others).map(|grant| vec![grant]));
        }

        let letters: usize = grants.iter().flatten().map(Grant::length).sum();

        if letters > MOST_LETTERS && problems.is_empty() {
            problems.push(forbidden(
                *first,
                format!(
                    "it takes {letters} letters to say what the agents of this program may do, and nobody reads more than {MOST_LETTERS} before agreeing"
                ),
                "Name folders in place of files, ask fewer agents, or split the program".to_owned(),
            ));
        }

        if !problems.is_empty() {
            return Err(in_order(problems));
        }

        let omitted = grants.iter().flatten().flat_map(omitted).collect();

        Ok((grants, omitted))
    }

    fn granted(
        &self,
        agent: &Block,
        place: (usize, Span),
        allowed: &[String],
        targets: &[Description],
    ) -> Result<Vec<Grant>, Vec<Problem>> {
        let named = targets_of(agent);

        let Some(first) = named.first() else {
            let (file, span) = self.place(agent.place).unwrap_or(place);

            let diagnostic = Diagnostic::new(
                Code::Setup,
                span,
                format!("a program asks `{}`, and nothing says on which target", agent.name),
            );

            let help = "Write `targets = [...]` in it. The first one that is here does the work";

            return Err(vec![Problem { file, diagnostic: diagnostic.with_help(help) }]);
        };

        let used: Vec<_> = named
            .iter()
            .filter(|name| allowed.iter().any(|allowed| allowed == *name))
            .filter_map(|name| targets.iter().find(|target| target.name == *name))
            .collect();

        if used.is_empty() {
            return Err(vec![forbidden(
                place,
                format!("this program may not ask `{}`, which is for `{first}`", agent.name),
                format!("Add \"{first}\" to `ask` in the `allow` of the main file"),
            )]);
        }

        let mut grants = Vec::new();
        let mut mistakes = Vec::new();

        for target in used {
            match target.grant(agent) {
                Some(Ok(grant)) => grants.push(grant),
                Some(Err(found)) => mistakes.extend(found),

                None => {}
            }
        }

        // The same mistake for two targets has the name of each in it, and one without a name is only one.
        mistakes.dedup();

        if mistakes.is_empty() { Ok(grants) } else { Err(self.problems(mistakes)) }
    }
}

fn omitted(grant: &Grant) -> impl Iterator<Item = Omission> {
    let Grant { target, agent, not_held, left_out, .. } = grant;

    not_held.iter().chain(left_out).map(move |gap| Omission {
        place: Place::default(),
        target: target.clone(),
        what: format!("{gap} when a program asks the agent `{agent}`"),
    })
}

fn forbidden((file, span): (usize, Span), message: String, help: String) -> Problem {
    let diagnostic = Diagnostic::new(Code::Permission, span, message).with_help(help);

    Problem { file, diagnostic }
}
