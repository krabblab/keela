//! Says which files and entries make a setup.

use keela_target::{Block, Format, Output, Outputs, Refused, Scope, Value};

use crate::{instructions, places, servers, settings, skills};

pub fn write(scope: Scope, blocks: &[Block]) -> Result<Vec<Output>, Refused> {
    let mut writer = Writer {
        scope,
        outputs: Outputs::default(),
        instructions: Vec::new(),
        servers: Vec::new(),
    };

    Refused::each(blocks, |block| writer.block(block))?;

    if let Some(section) = instructions::write(scope, &writer.instructions)? {
        writer.outputs.add(section)?;
    }

    Ok(writer.outputs.into_vec())
}

struct Writer {
    scope: Scope,
    outputs: Outputs,
    /// Those of all setups, because they share one file.
    instructions: Vec<String>,
    servers: Vec<String>,
}

impl Writer {
    fn block(&mut self, block: &Block) -> Result<(), Refused> {
        self.part(block).map_err(|refused| refused.of(block))
    }

    fn part(&mut self, block: &Block) -> Result<(), Refused> {
        match block.kind.as_str() {
            "setup" => self.setup(block),

            "skill" => skills::write(self.scope, block)?
                .into_iter()
                .try_for_each(|output| self.outputs.add(output)),

            "mcp" => self.server(block),

            other => Err(Refused::from(format!("Pi has nothing for a block like `{other}`"))),
        }
    }

    fn setup(&mut self, setup: &Block) -> Result<(), Refused> {
        if let Some(text) = setup.field("instructions").and_then(|field| field.value.as_text())
            && !self.instructions.iter().any(|other| other == text)
        {
            self.instructions.push(text.to_owned());
        }

        for (key, value) in settings::write(setup)? {
            self.entry(places::settings(self.scope), key, value)?;
        }

        // Several setups can share these.
        let inner = ["skills", "mcp"].iter().flat_map(|field| setup.listed(field));

        Refused::each(inner, |inner| self.block(inner))
    }

    fn server(&mut self, server: &Block) -> Result<(), Refused> {
        let Block { name, .. } = server;

        // One server can be in several setups.
        let is_same = |other: &&String| *other != name && servers::is_same(other, name);

        if let Some(other) = self.servers.iter().find(is_same) {
            return Err(Refused::from(format!(
                "Pi takes the servers `{other}` and `{name}` for one, because `-` and `_` are the same in the names of its \
                 tools. Give one of them another name"
            )));
        }

        self.servers.push(name.clone());

        let key = vec![servers::KEY.to_owned(), name.clone()];
        let value = servers::write(self.scope, server)?;

        self.entry(places::servers(self.scope), key, value)
    }

    fn entry(&mut self, path: String, key: Vec<String>, value: Value) -> Result<(), Refused> {
        self.outputs.add(Output::Entry { path, format: Format::Json, key, value })
    }
}
