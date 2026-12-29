//! Says which files and entries make a setup.

use keela_target::{Block, Format, Output, Outputs, Refused, Scope, Value};

use crate::places::{AGENTS, LOCAL_SETTINGS, RULES, SETTINGS, servers};
use crate::settings::Setting;
use crate::{agents, hooks, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, Refused> {
    let mut writer = Writer { scope, outputs: Outputs::default() };

    Refused::each(blocks, |block| writer.block(block))?;

    Ok(writer.outputs.into_vec())
}

struct Writer {
    scope: Scope,
    outputs: Outputs,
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

                self.file(path, agents::write(block)?)?;
                self.inner(block, &["skills", "mcp", "agents"])
            }

            "skill" => {
                skills::write(block)?.into_iter().try_for_each(|output| self.outputs.add(output))
            }

            "mcp" => {
                let key = vec!["mcpServers".to_owned(), block.name.clone()];
                let value = servers::write(self.scope, block)?;

                self.entry(servers(self.scope), key, value)
            }

            "hook" => {
                let (event, group) = hooks::write(block, None)?;

                self.item(vec!["hooks".to_owned(), event], group)
            }

            other => {
                Err(Refused::from(format!("Claude Code has nothing for a block like `{other}`")))
            }
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), Refused> {
        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text()) {
            // In a file with this at its beginning, the first lines would be fields and no text.
            let gap = if text.starts_with("---") { "\n" } else { "" };

            // A new `CLAUDE.md` would make Claude Code stop reading the `AGENTS.md` of a project. A rule does
            // not, and counts as much. See <https://code.claude.com/docs/en/memory#agents-md>.
            let path = format!("{RULES}{}.md", setup.name);

            self.file(path, format!("{gap}{}\n", text.trim_end_matches('\n')))?;
        }

        for setting in settings::write(self.scope, setup)? {
            match setting {
                Setting::Entry(key, value) => self.entry(SETTINGS, key, value)?,
                Setting::Local(key, value) => self.entry(LOCAL_SETTINGS, key, value)?,
                Setting::Item(key, value) => self.item(key, value)?,
            }
        }

        self.inner(setup, &["skills", "mcp", "hooks", "agents"])
    }

    /// Writes what stands in some fields of a block. Several blocks can share it.
    fn inner(&mut self, block: &Block, fields: &[&str]) -> Result<(), Refused> {
        Refused::each(fields.iter().flat_map(|field| block.listed(field)), |inner| {
            self.block(inner)
        })
    }

    fn file(&mut self, path: String, text: String) -> Result<(), Refused> {
        self.outputs.add(Output::File { path, text, is_executable: false })
    }

    fn entry(&mut self, path: &str, key: Vec<String>, value: Value) -> Result<(), Refused> {
        self.outputs.add(Output::Entry { path: path.to_owned(), format: Format::Json, key, value })
    }

    fn item(&mut self, key: Vec<String>, value: Value) -> Result<(), Refused> {
        self.outputs.add(Output::Item {
            path: SETTINGS.to_owned(),
            format: Format::Json,
            key,
            value,
        })
    }
}
