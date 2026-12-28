//! Says which files and entries make a setup.

use keela_target::values::option;
use keela_target::{Block, Format, Output, Outputs, Scope, Value, is_name};

use crate::describe::NAME;
use crate::options::PROFILE;
use crate::places::{AGENTS, CONFIG, profile};
use crate::{agents, hooks, instructions, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String> {
    let mut writer =
        Writer { scope, outputs: Outputs::default(), instructions: Vec::new(), limit: None };

    for block in blocks {
        writer.block(block, CONFIG)?;
    }

    if let Some(section) = instructions::write(scope, &writer.instructions, writer.limit)? {
        writer.outputs.add(section)?;
    }

    Ok(writer.outputs.into_vec())
}

struct Writer {
    scope: Scope,
    outputs: Outputs,
    /// Those of all setups, because they share one file.
    instructions: Vec<String>,
    /// How many bytes of them Codex reads, when a setup says it.
    limit: Option<i64>,
}

impl Writer {
    /// Writes a block. Its servers and hooks go into `config`.
    fn block(&mut self, block: &Block, config: &str) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "agent" => {
                let path = format!("{AGENTS}{}.toml", block.name);
                let text = agents::write(self.scope, block)?;

                self.outputs.add(Output::File { path, text, is_executable: false })?;
                self.inner(block, &["skills", "mcp"], config)
            }

            "skill" => skills::write(self.scope, block)?
                .into_iter()
                .try_for_each(|output| self.outputs.add(output)),

            "mcp" => {
                let key = vec!["mcp_servers".to_owned(), block.name.clone()];

                let value = servers::write(self.scope, block)?;

                self.entry(config, key, value)
            }

            "hook" => {
                let (event, value) = hooks::write(self.scope, block)?;

                self.outputs.add(Output::Item {
                    path: config.to_owned(),
                    format: Format::Toml,
                    key: vec!["hooks".to_owned(), event],
                    value,
                })
            }

            other => Err(format!("Codex has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
        let chosen = PROFILE.of(self.scope, setup)?.and_then(Value::as_text);

        if let Some(name) = chosen.filter(|name| !is_name(name)) {
            return Err(format!(
                "the profile {name:?} of the setup `{}` cannot be the name of a file. Use letters, digits, `-`, \
                 and `_`",
                setup.name
            ));
        }

        let path = chosen.map_or_else(|| CONFIG.to_owned(), profile);
        let settings = settings::write(self.scope, setup)?;

        // Without a file, Codex would know no such profile.
        let has_more =
            ["instructions", "mcp", "hooks"].iter().any(|name| setup.field(name).is_some());

        if let Some(name) = chosen.filter(|_| settings.is_empty() && !has_more) {
            return Err(format!(
                "the setup `{}` has nothing for its profile {name:?}. Give it a setting, instructions, a server, or \
                 a hook",
                setup.name
            ));
        }

        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text()) {
            // `AGENTS.md` counts for every profile, and these are only for one.
            if chosen.is_some() {
                let key = vec!["developer_instructions".to_owned()];

                self.entry(&path, key, Value::Text(text.to_owned()))?;
            } else if !self.instructions.iter().any(|other| other == text) {
                self.instructions.push(text.to_owned());
            }
        }

        for (key, value) in settings {
            self.entry(&path, key, value)?;
        }

        // Two setups cannot have different ones, because the setting is there once.
        if let Some(Value::Int(limit)) = option(setup, NAME, "project_doc_max_bytes") {
            self.limit = Some(*limit);
        }

        self.inner(setup, &["skills", "mcp", "hooks", "agents"], &path)
    }

    /// Writes what stands in some fields of a block. Several blocks can share it.
    fn inner(&mut self, block: &Block, fields: &[&str], config: &str) -> Result<(), String> {
        fields
            .iter()
            .flat_map(|field| block.listed(field))
            .try_for_each(|inner| self.block(inner, config))
    }

    fn entry(&mut self, path: &str, key: Vec<String>, value: Value) -> Result<(), String> {
        self.outputs.add(Output::Entry { path: path.to_owned(), format: Format::Toml, key, value })
    }
}
