//! Says which files and entries make a setup.

use keela_target::{Block, Format, Output, Outputs, Scope, Value};

use crate::rules::{self, Rule};
use crate::{agents, config, instructions, places, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, String> {
    let setups: Vec<_> = blocks.iter().filter(|block| block.kind == "setup").collect();
    let rules = rules::write(scope, &setups)?;

    let mut servers = Vec::new();

    for block in blocks {
        collect(block, &mut servers);
    }

    let mut writer = Writer {
        scope,
        config: places::config(scope),
        outputs: Outputs::default(),
        rules: &rules,
        servers: &servers,
    };

    // They are one list for OpenCode, whose order counts, so Keela has all of it or nothing.
    if !rules.is_empty() {
        let value = rules::values(&rules);

        config::look_at(&value, false).map_err(|why| format!("the rules of the setup: {why}"))?;
        writer.entry(vec![rules::KEY.to_owned()], value)?;
    }

    for block in blocks {
        writer.block(block)?;
    }

    Ok(writer.outputs.into_vec())
}

/// The names of all servers, also of those that only an agent has.
fn collect<'b>(block: &'b Block, found: &mut Vec<&'b str>) {
    found.extend(block.listed("mcp").map(|server| server.name.as_str()));

    for agent in block.listed("agents") {
        collect(agent, found);
    }
}

struct Writer<'w> {
    scope: Scope,
    /// The path of the configuration.
    config: String,
    outputs: Outputs,
    rules: &'w [Rule],
    servers: &'w [&'w str],
}

impl Writer<'_> {
    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "agent" => {
                let path = format!("{}{}.md", places::agents(self.scope), block.name);
                let text = agents::write(self.scope, block, self.rules, self.servers)?;

                self.outputs.add(Output::File { path, text, is_executable: false })?;
                self.inner(block, &["skills", "mcp", "agents"])
            }

            "skill" => skills::write(self.scope, block)?
                .into_iter()
                .try_for_each(|output| self.outputs.add(output)),

            "mcp" => {
                let key = [settings::SERVERS, "servers", &block.name].map(str::to_owned);

                let value = servers::write(self.scope, block)?;

                self.entry(key.into(), value)
            }

            other => Err(format!("OpenCode has nothing for a block like `{other}`")),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), String> {
        if let Some((file, name)) = instructions::write(self.scope, setup) {
            self.outputs.add(file)?;

            self.outputs.add(Output::Item {
                path: self.config.clone(),
                format: Format::Json,
                key: vec![instructions::KEY.to_owned()],
                value: Value::Text(name),
            })?;
        }

        for (key, value) in settings::write(self.scope, setup)? {
            self.entry(key, value)?;
        }

        self.inner(setup, &["skills", "mcp", "agents"])
    }

    /// Writes what stands in some fields of a block. Several blocks can share it.
    fn inner(&mut self, block: &Block, fields: &[&str]) -> Result<(), String> {
        fields.iter().flat_map(|field| block.listed(field)).try_for_each(|inner| self.block(inner))
    }

    fn entry(&mut self, key: Vec<String>, value: Value) -> Result<(), String> {
        self.outputs.add(Output::Entry {
            path: self.config.clone(),
            format: Format::Json,
            key,
            value,
        })
    }
}
