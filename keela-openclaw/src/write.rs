//! Says which files and entries make a setup, and which commands are left to a person.

use std::collections::BTreeSet;

use keela_target::values::get;
use keela_target::{Block, Command, Format, Output, Outputs, Proposal, Scope, Value, section};

use crate::options::{DENIED_TOOLS, MORE_TOOLS};
use crate::{channels, places, schedules, servers, settings, skills, variables};

/// How many commands Keela shows to a person.
const MOST_SCHEDULES: usize = 10;

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Proposal, String> {
    if scope == Scope::Project && !blocks.is_empty() {
        return Err(
            "OpenClaw has one setup for each person and none for a project. Apply it with `--home`"
                .to_owned(),
        );
    }

    // All setups share one file, so one of them can take away what another one needs.
    if blocks
        .iter()
        .any(|block| block.kind == "schedule" || block.listed("schedules").next().is_some())
        && !settings::can_read(blocks)
    {
        return Err(format!(
            "there is a schedule and no tool to open its file. Add \"read\" to `{}`, and take it out of `{}`",
            MORE_TOOLS.name, DENIED_TOOLS.name
        ));
    }

    let mut writer = Writer { people: people(blocks), ..Writer::default() };

    for block in blocks {
        writer.block(block)?;
    }

    if writer.commands.len() > MOST_SCHEDULES {
        return Err(format!(
            "there are {} schedules, and each needs a command that you run. Keela shows at most {MOST_SCHEDULES}",
            writer.commands.len()
        ));
    }

    if let Some(text) = section::write(places::INSTRUCTIONS, &writer.instructions)? {
        writer.outputs.add(Output::Section { path: places::INSTRUCTIONS.to_owned(), text })?;
    }

    Ok(Proposal { outputs: writer.outputs.into_vec(), commands: writer.commands })
}

/// How many can write to it alone, in all setups together, because they have the same conversations.
fn people(blocks: &[Block]) -> usize {
    let channels = blocks.iter().flat_map(|block| {
        let alone = (block.kind == "channel").then_some(block);

        block.listed("channels").chain(alone)
    });

    let people = channels.flat_map(|channel| {
        let platform = channel.field("platform").and_then(|field| field.value.as_text());

        channel.words("people").map(move |id| (platform, id))
    });

    people.collect::<BTreeSet<_>>().len()
}

#[derive(Default)]
struct Writer {
    outputs: Outputs,
    /// Those of all setups, because they share one file.
    instructions: Vec<String>,
    /// The platforms that are there, each with the name of its channel and what goes into the file for it.
    channels: Vec<(&'static str, String, Value)>,
    commands: Vec<Command>,
    people: usize,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "skill" => {
                skills::write(block)?.into_iter().try_for_each(|output| self.outputs.add(output))
            }

            "mcp" => {
                let key = [&servers::KEY[..], &[&block.name]].concat();

                self.entry(key, servers::write(block)?)
            }

            "channel" => self.channel(block),
            "schedule" => self.schedule(block),
            other => Err(format!("OpenClaw has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text())
            && !self.instructions.iter().any(|other| other == text)
        {
            self.instructions.push(text.to_owned());
        }

        for (key, value) in settings::write(setup, self.people)? {
            self.entry(key.iter().map(String::as_str).collect(), value)?;
        }

        // Several setups can share these.
        ["skills", "mcp", "channels", "schedules"]
            .iter()
            .flat_map(|field| setup.listed(field))
            .try_for_each(|inner| self.block(inner))
    }

    fn channel(&mut self, channel: &Block) -> Result<(), String> {
        let (platform, value) = channels::write(channel)?;

        match self.channels.iter().find(|(other, ..)| *other == platform) {
            Some((_, name, other)) if *other != value => {
                return Err(format!(
                    "the channels `{name}` and `{}` are both on {platform}, and a setup has one bot there. Put their people \
                     and groups into one of them",
                    channel.name
                ));
            }

            Some(_) => {}
            None => self.channels.push((platform, channel.name.clone(), value.clone())),
        }

        let people = get(&value, "allowFrom").cloned();

        self.entry(vec![channels::KEY, platform], value)?;

        self.entry(
            channels::commanders(platform).into(),
            people.unwrap_or_else(|| Value::List(Vec::new())),
        )
    }

    fn schedule(&mut self, schedule: &Block) -> Result<(), String> {
        self.outputs.add(schedules::file(schedule)?)?;

        let command = schedules::command(schedule)?;

        if !self.commands.contains(&command) {
            self.commands.push(command);
        }

        Ok(())
    }

    fn entry(&mut self, key: Vec<&str>, value: Value) -> Result<(), String> {
        self.outputs.add(Output::Entry {
            path: places::SETTINGS.to_owned(),
            format: Format::Json,
            key: key.into_iter().map(str::to_owned).collect(),
            value: variables::write(value),
        })
    }
}
