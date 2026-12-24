//! Says which files and entries make a setup.

use keela_target::{Block, Format, Output, Scope, Value};

use crate::places::{AGENTS, LOCAL_SETTINGS, RULES, SETTINGS, servers};
use crate::settings::Setting;
use crate::values::shown;
use crate::{agents, hooks, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String> {
    let mut writer = Writer { scope, outputs: Vec::new() };

    for block in blocks {
        writer.block(block)?;
    }

    Ok(writer.outputs)
}

struct Writer {
    scope: Scope,
    outputs: Vec<Output>,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "agent" => {
                let path = format!("{AGENTS}{}.md", block.name);

                self.file(path, agents::write(block)?)?;
                self.inner(block, &["skills", "mcp", "agents"])
            }

            "skill" => skills::write(block)?.into_iter().try_for_each(|output| self.add(output)),

            "mcp" => {
                let key = vec!["mcpServers".to_owned(), block.name.clone()];
                let value = servers::write(self.scope, block)?;

                self.entry(servers(self.scope), key, value)
            }

            "hook" => {
                let (event, group) = hooks::write(block, None)?;

                self.item(vec!["hooks".to_owned(), event], group)
            }

            other => Err(format!("Claude Code has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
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
    fn inner(&mut self, block: &Block, fields: &[&str]) -> Result<(), String> {
        fields.iter().flat_map(|field| block.listed(field)).try_for_each(|inner| self.block(inner))
    }

    fn file(&mut self, path: String, text: String) -> Result<(), String> {
        self.add(Output::File { path, text, is_executable: false })
    }

    fn entry(&mut self, path: &str, key: Vec<String>, value: Value) -> Result<(), String> {
        self.add(Output::Entry { path: path.to_owned(), format: Format::Json, key, value })
    }

    fn item(&mut self, key: Vec<String>, value: Value) -> Result<(), String> {
        self.add(Output::Item { path: SETTINGS.to_owned(), format: Format::Json, key, value })
    }

    /// Adds something unless it is there already. Two different things in one place are a mistake in the setup.
    fn add(&mut self, output: Output) -> Result<(), String> {
        if self.outputs.contains(&output) {
            return Ok(());
        }

        let place = |output: &Output| match output {
            Output::Entry { path, key, .. } => Some((path.clone(), key.clone())),
            Output::File { path, .. } => Some((path.to_ascii_lowercase(), Vec::new())),
            Output::Item { .. } | Output::Section { .. } => None,
        };

        let wanted = place(&output);

        if wanted.is_some() && self.outputs.iter().any(|other| place(other) == wanted) {
            let what = match &output {
                Output::Entry { path, key, .. } => format!("`{}` in {path}", shown(&key.join("."))),
                output => output.path().to_owned(),
            };

            return Err(format!("the setup needs {what} in two different ways. Keep one of them"));
        }

        self.outputs.push(output);

        Ok(())
    }
}
