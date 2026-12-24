//! Builds the files that a setup needs, for people who look at them or copy them by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use keela_compiler::Setup;
use keela_host::{Generated, Rendered, Targets, printable, render, working_folder};
use keela_target::{Block, Description, Proposal, Scope, only_for, targets_of};

use crate::report::{Files, GeneratedFile, NeededSecret, Report, count};

const FOLDER: &str = "build";

/// A setup, and what somebody wants from it.
pub struct Request<'a> {
    pub setup: &'a Setup,
    /// The file it is in.
    pub file: &'a Path,
    pub installed: &'a [Description],
    pub targets: &'a [&'a Description],
    /// Whether somebody named the target, which gets everything then.
    pub is_chosen: bool,
    pub scope: Scope,
    pub output: Option<PathBuf>,
}

/// Asks each target for its files, and puts them into a folder that no target reads.
pub fn run(request: &Request<'_>, report: &mut Report) {
    match generate(request) {
        Ok(files) => {
            report.summary = summary(&files, request.targets, request.scope);
            report.files = Some(files);
        }

        Err(why) => report.stop(why),
    }
}

/// The targets that a setup names, in the order of their names.
pub fn named<'d>(setup: &Setup, targets: &'d [Description]) -> Vec<&'d Description> {
    let named: Vec<_> = setup.blocks.iter().flat_map(targets_of).collect();

    let mut found: Vec<_> =
        targets.iter().filter(|target| named.contains(&target.name.as_str())).collect();

    found.sort_by(|one, other| one.name.cmp(&other.name));
    found
}

fn generate(request: &Request<'_>) -> Result<Files, String> {
    let Request { setup, file, installed, targets, is_chosen, scope, output } = request;
    let output = output.clone().unwrap_or_else(|| PathBuf::from(FOLDER));

    let mut rendered = Vec::new();
    let mut owners = BTreeMap::new();

    for target in *targets {
        let blocks = blocks_for(setup, target, *is_chosen);
        let outputs = proposal_of(target, *scope, &blocks)?.0.outputs;

        for made in render(&outputs, |secret| format!("${{{secret}}}")) {
            let path = format!("{}/{}", target.name, made.path);

            owners.insert(path.clone(), target.name.clone());
            rendered.push(Rendered { path, ..made });
        }
    }

    let from = file.parent().filter(|folder| !folder.as_os_str().is_empty()).map(Path::to_owned);
    let projects: Vec<_> = working_folder().ok().into_iter().chain(from).collect();

    Generated::put(&output, &rendered, installed, &projects).map_err(|error| error.to_string())?;

    let mut gone = Vec::new();

    for block in setup.blocks.iter().filter(|block| *is_chosen || !targets_of(block).is_empty()) {
        collect(block, &mut gone);
    }

    let is_left = |block: &&Block| !gone.contains(&(block.kind.as_str(), block.name.as_str()));
    let left = setup.blocks.iter().filter(is_left);

    let secrets = rendered.iter().flat_map(|file| {
        file.secrets.iter().map(|name| NeededSecret { name: name.clone(), path: file.path.clone() })
    });

    Ok(Files {
        folder: output.display().to_string(),
        secrets: secrets.collect(),
        left: left.map(|block| format!("{} `{}`", block.kind, block.name)).collect(),

        files: rendered
            .iter()
            .map(|file| GeneratedFile {
                target: owners[&file.path].clone(),
                path: file.path.clone(),
                shared: file.is_shared,
            })
            .collect(),
    })
}

/// Everything that goes along with a block.
fn collect<'b>(block: &'b Block, found: &mut Vec<(&'b str, &'b str)>) {
    found.push((&block.kind, &block.name));

    for field in &block.fields {
        for inner in block.listed(&field.name) {
            collect(inner, found);
        }
    }
}

/// The blocks that name a target, or all of them when somebody chose it.
pub fn blocks_for(setup: &Setup, target: &Description, is_chosen: bool) -> Vec<Block> {
    let is_for = |block: &&Block| is_chosen || targets_of(block).contains(&target.name.as_str());

    setup.blocks.iter().filter(is_for).cloned().collect()
}

/// Asks the plugin of a target what it needs, and gives the checksum of the plugin, too.
pub fn proposal_of(
    target: &Description,
    scope: Scope,
    blocks: &[Block],
) -> Result<(Proposal, String), String> {
    let Description { name, title, .. } = target;

    if !target.places.iter().any(|place| place.scope == scope) {
        return Err(match scope {
            Scope::Project => format!(
                "{title} keeps nothing in the folder of a project. Add `--home`, or choose another \
                 target with `--target`"
            ),

            Scope::Home => format!(
                "{title} keeps nothing for all projects. Leave out `--home`, or choose another \
                 target with `--target`"
            ),
        });
    }

    let targets = Targets::open().map_err(|error| error.to_string())?;

    let installed = targets.usable().0.into_iter().find(|one| one.description.name == *name);
    let installed = installed.ok_or_else(|| format!("the plugin for `{name}` was just removed"))?;
    let plugin = targets.plugin(&installed).map_err(|error| error.to_string())?;

    let proposal = plugin
        .write(target, scope, &only_for(blocks, target))
        .map_err(|error| format!("the plugin for {title} makes no files: {error}"))?;

    Ok((proposal, installed.sha256))
}

fn summary(files: &Files, targets: &[&Description], scope: Scope) -> String {
    let folder = printable(&files.folder);

    let mut lines = vec![format!(
        "Built {} into {folder}. No agent reads them there.",
        count(files.files.len(), "file")
    )];

    let place = match scope {
        Scope::Project => "the folder of a project",
        Scope::Home => "your home folder",
    };

    for Description { name, title, .. } in targets {
        if !files.files.iter().any(|file| file.target == *name) {
            lines.push(format!("{title} needs no files for this."));

            continue;
        }

        lines.push(format!("Copy what is in {folder}/{name} into {place} for {title}."));
    }

    if files.files.iter().any(|file| file.shared) {
        lines.push(
            "A shared file has only what the setup adds. If you have one, add it there instead of \
             copying over it."
                .to_owned(),
        );
    }

    for NeededSecret { name, path } in &files.secrets {
        lines.push(format!(
            "{folder}/{path} needs the value of `{name}` where it says `${{{name}}}`."
        ));
    }

    if !files.left.is_empty() {
        lines.push(format!("Without `targets`, these go nowhere: {}.", files.left.join(", ")));
    }

    lines.join("\n")
}
