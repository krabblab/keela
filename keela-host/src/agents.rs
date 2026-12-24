//! The agents on this computer that a program can ask, and whether it may ask one.

use std::path::PathBuf;

use keela_target::{Block, Grant, targets_of};

use crate::permissions::{Permissions, search};
use crate::plugins::Plugin;
use crate::targets::{Installed, Targets, TargetsError};

/// What is here for the agents that a program can ask.
#[derive(Debug, Clone, Default)]
pub struct Agents {
    /// Each target that the program names in its permission.
    targets: Vec<(String, Result<Here, String>)>,
    /// What each agent may do on the target that does its work here, or why it has none. A person agrees to this, and
    /// the same decides about every call.
    shown: Vec<Result<Grant, String>>,
}

/// A target whose agent can be asked on this computer.
#[derive(Debug, Clone)]
pub struct Here {
    /// Its plugin, which is the only one that is used.
    pub installed: Installed,
    /// The whole path of the agent's program.
    pub program: PathBuf,
}

impl Here {
    /// The plugin, once it is certain that it is still the one that was installed.
    pub(crate) fn plugin(&self) -> Result<Plugin, TargetsError> {
        Targets::open()?.plugin(&self.installed)
    }
}

impl Agents {
    /// Looks for the plugin and the program of each target, once. Nothing runs.
    pub fn find(permissions: &Permissions) -> Self {
        if permissions.ask.is_empty() {
            return Self::default();
        }

        let targets = Targets::open();

        let find = |name: &String| {
            let targets = targets.as_ref().map_err(ToString::to_string)?;

            here(targets, name).map_err(|why| format!("`{name}` is not installed here: {why}"))
        };

        let targets = permissions.ask.iter().map(|name| (name.clone(), find(name))).collect();

        let mut agents = Self { targets, shown: Vec::new() };

        let shown = permissions.agents.iter().filter_map(|grants| agents.shown_of(grants));

        agents.shown = shown.collect();
        agents
    }

    /// What one agent may do here, out of what it may do on each of its targets.
    fn shown_of(&self, grants: &[Grant]) -> Option<Result<Grant, String>> {
        let first = grants.first()?;

        if first.is_for_others() {
            return Some(Ok(first.clone()));
        }

        let here = match self.choose(&first.agent, grants.iter().map(|grant| &*grant.target)) {
            Ok(here) => here,

            Err(why) => {
                return Some(Err(format!("nobody can do the work of `{}`: {why}", first.agent)));
            }
        };

        let name = &here.installed.description.name;

        grants.iter().find(|grant| grant.target == *name).cloned().map(Ok)
    }

    /// What each agent may do here, for whoever has to agree. Everybody that is asked later is held to it.
    ///
    /// # Errors
    ///
    /// Fails when nobody can do the work of one of them.
    pub fn shown(&self) -> Result<Vec<&Grant>, String> {
        self.shown.iter().map(|shown| shown.as_ref().map_err(Clone::clone)).collect()
    }

    /// What is here of a target, or why its agent cannot be asked.
    pub fn of(&self, target: &str) -> Option<&Result<Here, String>> {
        self.targets.iter().find(|(name, _)| name == target).map(|(_, here)| here)
    }

    /// The target that does the work of an agent: the first that it names, the program may ask, and this computer
    /// has. Whatever happens then, no other one takes its place.
    ///
    /// # Errors
    ///
    /// Says why there is none.
    pub fn choose<'n>(
        &self,
        agent: &str,
        targets: impl IntoIterator<Item = &'n str>,
    ) -> Result<&Here, String> {
        let mut first = None;
        let mut why = None;

        for target in targets {
            first = first.or(Some(target));

            match self.of(target) {
                Some(Ok(here)) => return Ok(here),
                Some(Err(missing)) => why = why.or(Some(missing.clone())),

                None => {}
            }
        }

        Err(why.unwrap_or_else(|| match first {
            Some(target) => format!(
                "this program may not ask `{target}`. Add it to `ask = [...]` in the `allow` of its main file"
            ),

            None => format!(
                "nothing says on which target `{agent}` is asked. Write `targets = [...]` in it"
            ),
        }))
    }

    /// Decides whether a program may ask an agent, which can be another one than those that a person was shown.
    pub(crate) fn may_ask(&self, agent: &Block) -> Result<&Here, String> {
        let here = self.choose(&agent.name, targets_of(agent))?;

        let target = &here.installed.description;

        let grant = match target.grant(agent) {
            Some(Ok(grant)) => grant,

            // The first one is enough, and a failure has no place in the source.
            Some(Err(mistakes)) => {
                let why = mistakes.first().map_or("", |mistake| &mistake.message);

                return Err(format!("cannot ask `{}`: {why}", agent.name));
            }

            None => return Err(format!("the plugin for {} cannot ask its agent", target.title)),
        };

        match grant.beyond(self.shown.iter().flatten()) {
            None => Ok(here),

            Some(more) => Err(format!(
                "nobody agreed that {more} on {}. Write this agent at the top of a file, so that Keela can show it",
                target.title
            )),
        }
    }
}

fn here(targets: &Targets, name: &str) -> Result<Here, String> {
    let (usable, wrong) = targets.usable();

    let Some(installed) = usable.into_iter().find(|one| one.description.name == name) else {
        return Err(wrong
            .map_or_else(|| "Keela has no plugin for it".to_owned(), |error| error.to_string()));
    };

    let Some(asks) = &installed.description.asks else {
        return Err("its plugin cannot ask its agent".to_owned());
    };

    let program = search(&asks.program)
        .map_err(|_| format!("there is no program `{}` in the folders of `PATH`", asks.program))?;

    // Somebody could have changed it since it was installed.
    targets.plugin(&installed).map_err(|error| error.to_string())?;

    Ok(Here { installed, program })
}
