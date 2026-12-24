//! Gives work to an agent. The plugin only says how, and everything that starts, waits, and ends is here.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};
use std::thread;

use keela_target as target;
use keela_target::{Argument, Call, names_secret, quoted};
use rust_decimal::Decimal;
use wasmtime::Linker;

use crate::agents::Here;
use crate::amounts::{Amount, Measure};
use crate::answers::Wanted;
use crate::areas::closed_by_itself;
use crate::commands::{LOOK, ended_by};
use crate::files::{Attempt, cause, finish};
use crate::folders::{self, Temporary};
use crate::keys::Keys;
use crate::operations::{MODULE, items};
use crate::paths::plain_form;
use crate::permissions::program_folders;
use crate::plugins::PluginError;
use crate::process::{Ended, Limits, Running, Unended};
use crate::setups::Teller;
use crate::state::{Host, Outcome, Ref, Shared, State, reserve, take, text, text_in, wrong};
use crate::stop::{Stop, Why};
use crate::value::Value;

/// How long an agent may take when it has no `timeout`.
const USUAL_LIMIT: Amount =
    Amount { of: Measure::Duration, value: Decimal::from_parts(600, 0, 0, false, 0) };

/// How many agents work at once for one program. Each costs its user money, and many of them would only wait for
/// the same service.
const MOST_AT_ONCE: usize = 4;

/// How much an agent may write until it is stopped.
const MOST_OUTPUT: usize = 4_000_000;

/// How much is kept of what it says beside that. The end says why something failed.
const MOST_SAID: usize = 100_000;

/// From here on, the value of a variable is looked for in what an agent says.
const SHORTEST_KEY: usize = 12;

/// The start of the name of a folder for one call.
const CALL: &str = "ask";

/// What every agent gets of the environment, beside the few that its plugin names. Everything else stays here, because it often holds keys, and a prompt can
/// come from a stranger.
const ENVIRONMENT: [&str; 47] = [
    // Where its files, its login, and other programs are.
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "TMPDIR",
    // How people write here.
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    // How it reaches its model.
    "ALL_PROXY",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "all_proxy",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    // The same for Windows, where most programs do not start without some of it.
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "COMMONPROGRAMFILES",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
];

pub(crate) fn add_to(linker: &mut Linker<State>) -> Outcome<()> {
    linker.func_wrap(
        MODULE,
        "ask",
        |mut host: Host<'_>, agent: Ref, prompt: Ref, place: Ref| {
            let answer = match answer(&mut host, agent, prompt, None)? {
                Ok(answer) => Ok(Value::Text(text(&mut host, answer)?)),
                Err(problem) => Err(problem),
            };

            finish(&mut host, answer, place)
        },
    )?;

    linker.func_wrap(
        MODULE,
        "ask_for",
        |mut host: Host<'_>, agent: Ref, prompt: Ref, defaults: Ref, note: u32, place: Ref| {
            let defaults = items(&mut host, defaults)?;
            let shared = host.data().shared.clone();
            let image = &shared.image;
            let note =
                image.answers.get(note as usize).ok_or_else(|| wrong("a type is missing"))?;

            let name = match take(&host, agent)? {
                Value::Block(agent) => agent.of.name.of.to_string(),
                _ => return Err(wrong("an agent was expected")),
            };

            let wanted = Wanted { image, note };

            let answer = match answer(&mut host, agent, prompt, Some(wanted.schema()))? {
                Ok(answer) => wanted
                    .read(&mut host, &answer, &defaults)?
                    .map_err(|why| format!("`{name}` gave no {}: {why}", quoted(&wanted.name()))),

                Err(problem) => Err(problem),
            };

            finish(&mut host, answer, place)
        },
    )?;

    Ok(())
}

/// The right to have an agent work, which others wait for.
struct Turn<'s>(&'s Mutex<usize>);

impl<'s> Turn<'s> {
    fn wait(shared: &'s Shared) -> Outcome<Self> {
        loop {
            goes_on(shared)?;

            {
                let mut asking = shared.asking.lock().unwrap_or_else(PoisonError::into_inner);

                if *asking < MOST_AT_ONCE {
                    *asking += 1;

                    return Ok(Self(&shared.asking));
                }
            }

            thread::sleep(LOOK);
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
    }
}

/// How long an agent may take, and who said so.
#[derive(Clone, Copy)]
struct Limit {
    time: Amount,
    is_own: bool,
}

impl Limit {
    fn of(agent: &target::Block) -> Self {
        let own = agent.field("timeout").and_then(|field| match &field.value {
            target::Value::Duration(seconds) => Decimal::from_str(seconds).ok(),
            _ => None,
        });

        own.map_or(Self { time: USUAL_LIMIT, is_own: false }, |value| Self {
            time: Amount { of: Measure::Duration, value },
            is_own: true,
        })
    }

    fn message(self, agent: &str) -> String {
        let which = if self.is_own {
            format!("its `timeout` of {}", self.time)
        } else {
            format!("{}, which is the limit for an agent without a `timeout`", self.time)
        };

        format!("`{agent}` took longer than {which}, and was stopped. What it did until then stays")
    }
}

/// Fails when another round stopped the program.
fn goes_on(shared: &Shared) -> Outcome<()> {
    if shared.is_stopping.load(Ordering::Relaxed) {
        return Err(Stop::because(Why::Interrupted));
    }

    Ok(())
}

/// Has an agent do something, and waits for its answer. No message holds the prompt, or what an agent wrote beside
/// the reason that its plugin finds. That one can quote the prompt.
fn answer(
    host: &mut Host<'_>,
    agent: Ref,
    prompt: Ref,
    schema: Option<serde_json::Value>,
) -> Attempt<String> {
    let (agent, prompt) = (take(host, agent)?, text_in(host, prompt)?);
    let shared = host.data().shared.clone();

    let Some(target::Value::Block(agent)) = Teller::new(&shared.image).told(&agent) else {
        return Ok(Err("this agent is too large to be asked".to_owned()));
    };

    let here = match shared.agents.may_ask(&agent) {
        Ok(here) => here,
        Err(why) => return Ok(Err(why)),
    };

    // It is in the task, in the question to the plugin, in its answer, and on its way to the agent.
    let _charge = reserve(host, 4 * prompt.of.len())?;
    let _turn = Turn::wait(&shared)?;

    let work = Work { shared: &shared, here, agent: &agent, limit: Limit::of(&agent) };

    let answer = work.done(&prompt.of, schema);

    // It could have failed only because the program ends.
    goes_on(&shared)?;

    Ok(answer)
}

/// One task of one agent.
struct Work<'w> {
    shared: &'w Shared,
    here: &'w Here,
    agent: &'w target::Block,
    limit: Limit,
}

impl Work<'_> {
    fn done(&self, prompt: &str, schema: Option<serde_json::Value>) -> Result<String, String> {
        let name = &self.agent.name;
        let description = &self.here.installed.description;
        let title = &description.title;

        let cannot = |why: &dyn std::fmt::Display| format!("cannot ask `{name}`: {why}");
        let by_plugin = |error: PluginError| cannot(&format!("the plugin for {title}: {error}"));

        let folder = self.shared.reach.folder().map_err(|error| cannot(&cause(&error)))?;

        if let Some(path) = closed_by_itself(folder, self.agent) {
            return Err(cannot(&if path == "." {
                "its `deny` closes the folder of the work".to_owned()
            } else {
                format!(
                    "its `allow` opens {path:?}, and its `deny` closes that. Take one of them out"
                )
            }));
        }

        let task = description
            .task(self.agent, prompt.to_owned(), schema)
            .ok_or_else(|| cannot(&format!("the plugin for {title} cannot ask its agent")))?;

        // Somebody could have changed it since the program began, also while the agent worked.
        let plugin = || {
            let plugin = self.here.plugin().map_err(|error| cannot(&error))?;

            Ok::<_, String>(plugin.without_keys(self.keys()))
        };

        let call = plugin()?.call(description, &task).map_err(by_plugin)?;

        let Ended { status, output, said } = self.run(call)?;

        let Some(status) = status.code() else {
            let signal = ended_by(&status).unwrap_or_default();

            return Err(format!("`{name}` was ended by signal {signal}"));
        };

        let output = String::from_utf8(output)
            .map_err(|_| format!("cannot read what `{name}` wrote: it is not text"))?;

        let keys = self.keys();
        let errors = String::from_utf8_lossy(&said);

        // Only the end is kept of a long one, which can begin in the middle of a key.
        let errors = if said.len() >= MOST_SAID {
            keys.without_at_start(&errors)
        } else {
            keys.without(&errors)
        };

        let outcome = target::Outcome { status, output, errors, has_schema: task.schema.is_some() };

        match plugin()?.reply(outcome) {
            Ok(reply) => match keys.in_text(&reply.text) {
                Some(variable) => Err(format!(
                    "the answer of `{name}` has the value of `{variable}` in it, so nobody gets it"
                )),

                None => Ok(reply.text),
            },

            Err(PluginError::Failed(why)) => Err(format!("`{name}` gave no answer: {why}")),

            Err(error) => {
                Err(format!("cannot read the answer of `{name}`: the plugin for {title}: {error}"))
            }
        }
    }

    /// The variables of its own that the agent gets.
    fn variables(&self) -> impl Iterator<Item = &String> {
        self.here.installed.description.asks.iter().flat_map(|asks| &asks.variables)
    }

    /// Those that could be a key, each with its value, which no text of the agent may show. A short one can be a word.
    fn keys(&self) -> Keys {
        // The others say where something is, and an answer can well name that.
        let names = self.variables().filter(|name| names_secret(name));
        let values = names.filter_map(|name| Some((name.clone(), std::env::var(name).ok()?)));

        Keys::new(values.filter(|(_, value)| value.len() >= SHORTEST_KEY))
    }

    /// Starts the agent as its plugin says, and waits for its end.
    fn run(&self, call: Call) -> Result<Ended, String> {
        let name = &self.agent.name;
        let program = &self.here.program;

        let cannot = |error: io::Error| {
            format!("cannot start `{}` for `{name}`: {}", program.display(), cause(&error))
        };

        let (given, arguments) = self.given(&call)?;

        let mut command = Command::new(program);
        let own = self.variables().map(String::as_str);

        let around =
            ENVIRONMENT.into_iter().chain(own).filter_map(|name| Some((name, value_of(name)?)));

        command.args(arguments).env_clear().envs(around);
        command.current_dir(self.shared.reach.folder().map_err(cannot)?);

        match folders_of_programs() {
            Some(folders) => command.env("PATH", folders),
            None => command.env_remove("PATH"),
        };

        // Windows looks in the folder of the work first, where a stranger can have put something.
        if cfg!(windows) {
            command.env("NoDefaultCurrentDirectoryInExePath", "1");
        }

        let until = self.limit.time.until().ok_or_else(|| self.limit.message(name))?;
        let running =
            Running::start_agent(&mut command, call.input.into_bytes()).map_err(cannot)?;

        let limits = Limits {
            until,
            most_memory: None,
            most_output: MOST_OUTPUT,
            most_said: MOST_SAID,
            keeps_end: true,
        };

        let ended = running.finish(&limits, || goes_on(self.shared).is_ok());

        // Only now nobody reads them any more.
        drop(given);

        ended.map_err(|error| match error {
            Unended::Slow => self.limit.message(name),

            Unended::Long => format!(
                "`{name}` wrote more than {} MB, and was stopped. What it did until then stays",
                MOST_OUTPUT / 1_000_000
            ),

            Unended::Large | Unended::Refused => format!("`{name}` was stopped"),
            Unended::Lost(error) => cannot(error),
        })
    }

    /// Makes the files of a call, and its arguments with their places. The files are there as long as the folder is.
    fn given(&self, call: &Call) -> Result<(Option<Temporary>, Vec<PathBuf>), String> {
        let cannot = |error: io::Error| {
            format!("cannot keep what `{}` has to know: {}", self.agent.name, cause(&error))
        };

        let folder = if call.files.is_empty() {
            None
        } else {
            Some(Temporary::new_in(&self.folder_of_calls()?, CALL).map_err(cannot)?)
        };

        if let Some(folder) = &folder {
            for file in &call.files {
                let mut options = File::options();

                options.write(true).create_new(true);

                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

                options
                    .open(folder.path().join(&file.name))
                    .and_then(|mut new| new.write_all(file.text.as_bytes()))
                    .map_err(cannot)?;
            }
        }

        let arguments = call.arguments.iter().map(|argument| match argument {
            Argument::Text(text) | Argument::Schema(text) => PathBuf::from(text),

            // The answer was checked, so a file has a folder.
            Argument::File(name) => {
                let path = folder.as_ref().map(|folder| folder.path().join(name));

                path.map(|path| plain_form(&path)).unwrap_or_default()
            }
        });

        let arguments = arguments.collect();

        Ok((folder, arguments))
    }

    /// A folder for the files of calls that this program cannot reach. Otherwise it could give an agent other
    /// instructions than those that somebody was shown.
    fn folder_of_calls(&self) -> Result<PathBuf, String> {
        let is_apart =
            |folder: &PathBuf| !self.shared.reach.can_reach(folder, &format!("keela-{CALL}-"));

        let usual = std::env::temp_dir();

        if usual.is_absolute() && is_apart(&usual) {
            return Ok(usual);
        }

        let name = &self.agent.name;

        let own = usual_calls().filter(is_apart).ok_or_else(|| {
            format!(
                "cannot ask `{name}`: this program may read or write every folder where Keela could keep what its agent has to know. Name less in `read` and `write`"
            )
        })?;

        folders::make_private(&own)
            .map_err(|error| format!("cannot keep what `{name}` has to know: {}", cause(&error)))?;

        Ok(own)
    }
}

/// Where the files of calls are when a program can reach the folder for temporary ones.
pub(crate) fn usual_calls() -> Option<PathBuf> {
    folders::caches().map(|caches| caches.join("calls"))
}

/// The folders in which the agent finds other programs. One without a whole path would be in the folder of the work.
fn folders_of_programs() -> Option<OsString> {
    std::env::var_os("PATH")?;
    std::env::join_paths(program_folders()).ok()
}

/// A variable as the agent gets it. One with a path has the form that every program can use.
fn value_of(name: &str) -> Option<OsString> {
    std::env::var_os(name).map(|value| plain_form(Path::new(&value)).into_os_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nobody waits for the usual limit in a test.
    #[test]
    fn a_failure_says_which_limit_it_was() {
        let agent = |fields: &str| {
            let agent = format!(r#"{{"kind":"agent","name":"clerk","fields":[{fields}]}}"#);

            Limit::of(&serde_json::from_str(&agent).unwrap()).message("clerk")
        };

        let stays = "and was stopped. What it did until then stays";

        assert_eq!(
            agent(""),
            format!(
                "`clerk` took longer than 10 minutes, which is the limit for an agent without a `timeout`, {stays}"
            )
        );

        assert_eq!(
            agent(r#"{"name":"timeout","value":{"duration":"90"}}"#),
            format!("`clerk` took longer than its `timeout` of 90 seconds, {stays}")
        );
    }
}
