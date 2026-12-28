//! Says which files and entries make a setup.

use keela_target::{Block, Format, Output, Outputs, Refused, Scope, Value};

use crate::places::{AGENTS, POLICY, SETTINGS};
use crate::{agents, hooks, instructions, rules, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, Refused> {
    let mut writer = Writer { scope, outputs: Outputs::default(), instructions: Vec::new() };

    Refused::each(blocks, |block| writer.block(block))?;

    if let Some(section) = instructions::write(scope, &writer.instructions)? {
        if let Some(setup) = blocks.iter().find(|block| settings::hides_instructions(block)) {
            return Err(Refused::field(
                "gemini_cli.context_files",
                format!(
                    "the setup `{}` has `context_files` without `GEMINI.md`, so Gemini CLI would not read the instructions. \
                     Add it to the list",
                    setup.name
                ),
            )
            .of(setup));
        }

        writer.outputs.add(section)?;
    }

    Ok(writer.outputs.into_vec())
}

struct Writer {
    scope: Scope,
    outputs: Outputs,
    /// Those of all setups, because they share one file.
    instructions: Vec<String>,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), Refused> {
        self.part(block).map_err(|refused| refused.of(block))
    }

    fn part(&mut self, block: &Block) -> Result<(), Refused> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "agent" => {
                let path = format!("{AGENTS}{}.md", block.name);
                let text = agents::write(block)?;

                self.outputs.add(Output::File { path, text, is_executable: false })?;
                self.inner(block, &["skills", "mcp"])
            }

            "skill" => {
                skills::write(block)?.into_iter().try_for_each(|output| self.outputs.add(output))
            }

            "mcp" => {
                let key = vec!["mcpServers".to_owned(), block.name.clone()];
                let value = servers::write(self.scope, block)?;

                self.entry(key, value)
            }

            "hook" => {
                let (event, group) = hooks::write(block)?;

                self.outputs.add(Output::Item {
                    path: SETTINGS.to_owned(),
                    format: Format::Json,
                    key: vec!["hooks".to_owned(), event],
                    value: group,
                })
            }

            other => {
                Err(Refused::from(format!("Gemini CLI has nothing for a block like `{other}`")))
            }
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), Refused> {
        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text())
            && !self.instructions.iter().any(|other| other == text)
        {
            self.instructions.push(text.to_owned());
        }

        for (key, value) in settings::write(self.scope, setup)? {
            self.entry(key, value)?;
        }

        for value in rules::write(setup)? {
            self.outputs.add(Output::Item {
                path: POLICY.to_owned(),
                format: Format::Toml,
                key: vec![rules::KEY.to_owned()],
                value,
            })?;
        }

        self.inner(setup, &["skills", "mcp", "hooks", "agents"])
    }

    /// Writes what stands in some fields of a block. Several blocks can share it.
    fn inner(&mut self, block: &Block, fields: &[&str]) -> Result<(), Refused> {
        Refused::each(fields.iter().flat_map(|field| block.listed(field)), |inner| {
            self.block(inner)
        })
    }

    fn entry(&mut self, key: Vec<String>, value: Value) -> Result<(), Refused> {
        self.outputs.add(Output::Entry {
            path: SETTINGS.to_owned(),
            format: Format::Json,
            key,
            value,
        })
    }
}
