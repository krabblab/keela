//! Says which files and entries make a setup, and which commands are left to a person.

use std::collections::BTreeSet;

use keela_target::{
    Block, Command, Format, Output, Outputs, Part, Proposal, Scope, Value, section,
};

use crate::channels::{self, Written};
use crate::describe::PROGRAM;
use crate::{places, schedules, servers, settings, skills, variables};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Proposal, String> {
    if scope == Scope::Project && !blocks.is_empty() {
        return Err(
            "Hermes has one setup for each person and none for a project. Apply it with `--home`"
                .to_owned(),
        );
    }

    let mut writer = Writer::default();

    for block in blocks {
        writer.block(block)?;
    }

    for name in std::mem::take(&mut writer.secrets) {
        let value = Value::Secret(vec![Part::Secret(name.clone())]);

        writer.variable(&variables::variable(&name), value)?;
    }

    if let Some(text) = section::write(places::INSTRUCTIONS, &writer.instructions)? {
        writer.outputs.add(Output::Section { path: places::INSTRUCTIONS.to_owned(), text })?;
    }

    let commands = commands(&writer.channels);

    Ok(Proposal { outputs: writer.outputs.into_vec(), commands })
}

fn commands(channels: &[(Written, String)]) -> Vec<Command> {
    let command = |words: &[&str], why: &str, when: &str| Command {
        words: [PROGRAM].iter().chain(words).map(|word| (*word).to_owned()).collect(),
        why: why.to_owned(),
        when: when.to_owned(),
    };

    let is_on = |platform: &str| channels.iter().any(|(channel, _)| channel.platform == platform);

    let sign_in = is_on("whatsapp").then(|| {
        command(
            &["whatsapp"],
            "WhatsApp has no token, so you sign in there with a code for your phone",
            "Once, before the Gateway starts",
        )
    });

    let restart = (!channels.is_empty()).then(|| {
        command(
            &["gateway", "restart"],
            "The Gateway only finds a new channel or token when it starts",
            "When a channel or a token is new, and the Gateway runs already",
        )
    });

    sign_in.into_iter().chain(restart).collect()
}

#[derive(Default)]
struct Writer {
    outputs: Outputs,
    /// Those of all setups, because they share one file.
    instructions: Vec<String>,
    /// The channels that are there, each with its name.
    channels: Vec<(Written, String)>,
    /// The secrets that the settings name.
    secrets: BTreeSet<String>,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "skill" => {
                skills::write(block)?.into_iter().try_for_each(|output| self.outputs.add(output))
            }

            "mcp" => {
                let key = vec![servers::KEY.to_owned(), block.name.clone()];

                self.setting(key, servers::write(block)?)
            }

            "channel" => self.channel(block),

            "schedule" => schedules::write(block)?.into_iter().try_for_each(|(key, value)| {
                self.outputs.add(Output::Entry {
                    path: places::JOBS.to_owned(),
                    format: Format::Json,
                    key,
                    value,
                })
            }),

            other => Err(format!("Hermes has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text())
            && !self.instructions.iter().any(|other| other == text)
        {
            self.instructions.push(text.to_owned());
        }

        for (key, value) in settings::write(setup)? {
            self.setting(key, value)?;
        }

        // Several setups can share these.
        ["skills", "mcp", "channels", "schedules"]
            .iter()
            .flat_map(|field| setup.listed(field))
            .try_for_each(|inner| self.block(inner))
    }

    fn channel(&mut self, channel: &Block) -> Result<(), String> {
        let written = channels::write(channel)?;

        let platform = written.platform;

        match self.channels.iter().find(|(other, _)| other.platform == platform) {
            Some((other, name)) if *other != written => {
                return Err(format!(
                    "the channels `{name}` and `{}` are both on {platform}, and a setup has one bot there. Put their people \
                     and groups into one of them",
                    channel.name
                ));
            }

            Some(_) => return Ok(()),

            None => {}
        }

        for (name, value) in &written.variables {
            self.variable(name, value.clone())?;
        }

        let (key, value) = written.setting.clone();

        self.setting(key, value)?;
        self.channels.push((written, channel.name.clone()));

        Ok(())
    }

    fn setting(&mut self, key: Vec<String>, value: Value) -> Result<(), String> {
        let value = variables::write(value, &mut self.secrets)?;

        self.outputs.add(Output::Entry {
            path: places::SETTINGS.to_owned(),
            format: Format::Yaml,
            key,
            value,
        })
    }

    fn variable(&mut self, name: &str, value: Value) -> Result<(), String> {
        self.outputs.add(Output::Entry {
            path: places::VARIABLES.to_owned(),
            format: Format::Env,
            key: vec![name.to_owned()],
            value,
        })
    }
}
