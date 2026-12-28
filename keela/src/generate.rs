//! Builds the files that a setup needs, for people who look at them or copy them by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use keela_compiler::Setup;
use keela_host::{Generated, PluginError, Rendered, Targets, printable, render, working_folder};
use keela_syntax::MAX_ERRORS;
use keela_target::{Block, Description, Proposal, Scope, only_for, targets_of};

use keela_types::{Problem, Project};

use crate::check;
use crate::report::{Files, GeneratedFile, NeededSecret, Report, count};

const FOLDER: &str = "build";

/// A setup, and what somebody wants from it.
pub struct Request<'a> {
    pub setup: &'a Setup,
    /// The file it is in.
    pub file: &'a Path,
    pub project: &'a Project,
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

        Err(why) => why.tell(request.file, request.project, report),
    }
}

/// Why there are no files for a setup.
pub enum Unmade {
    /// Something in the source is wrong, and it shows only once a target gets the setup.
    Mistakes(Vec<Problem>),
    Stopped(String),
}

impl From<String> for Unmade {
    fn from(why: String) -> Self {
        Self::Stopped(why)
    }
}

impl Unmade {
    pub fn tell(self, file: &Path, project: &Project, report: &mut Report) {
        match self {
            Self::Mistakes(problems) => check::add(report, file, project, problems),
            Self::Stopped(why) => report.stop(why),
        }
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

fn generate(request: &Request<'_>) -> Result<Files, Unmade> {
    let Request { setup, file, project, targets, is_chosen, scope, output } = request;
    let output = output.clone().unwrap_or_else(|| PathBuf::from(FOLDER));

    let mut rendered = Vec::new();
    let mut owners = BTreeMap::new();

    for Proposed { target, proposal, .. } in proposals(setup, targets, *scope, *is_chosen)? {
        for made in render(&proposal.outputs, |secret| format!("${{{secret}}}")) {
            let path = format!("{}/{}", target.name, made.path);

            owners.insert(path.clone(), target.name.clone());
            rendered.push(Rendered { path, ..made });
        }
    }

    let from = file.parent().filter(|folder| !folder.as_os_str().is_empty()).map(Path::to_owned);
    let projects: Vec<_> = working_folder().ok().into_iter().chain(from).collect();

    Generated::put(&output, &rendered, project.targets(), &projects)
        .map_err(|error| error.to_string())?;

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
fn blocks_for(setup: &Setup, target: &Description, is_chosen: bool) -> Vec<Block> {
    let is_for = |block: &&Block| is_chosen || targets_of(block).contains(&target.name.as_str());

    setup.blocks.iter().filter(is_for).cloned().collect()
}

/// What the plugin of a target proposes for a setup.
pub struct Proposed<'t> {
    pub target: &'t Description,
    pub blocks: Vec<Block>,
    pub proposal: Proposal,
    /// The checksum of the plugin.
    pub sha256: String,
}

/// Asks every target what it needs, and goes on after one that refuses a part, so that people hear of all of them.
pub fn proposals<'t>(
    setup: &Setup,
    targets: &[&'t Description],
    scope: Scope,
    is_chosen: bool,
) -> Result<Vec<Proposed<'t>>, Unmade> {
    let mut found = Vec::new();
    let mut mistakes = Vec::new();

    for target in targets {
        match proposal_of(setup, target, scope, blocks_for(setup, target, is_chosen)) {
            Ok(proposed) => found.push(proposed),
            Err(Unmade::Mistakes(more)) => mistakes.extend(more),
            Err(stopped) => return Err(stopped),
        }
    }

    mistakes.truncate(MAX_ERRORS);

    if mistakes.is_empty() { Ok(found) } else { Err(Unmade::Mistakes(mistakes)) }
}

fn proposal_of<'t>(
    setup: &Setup,
    target: &'t Description,
    scope: Scope,
    blocks: Vec<Block>,
) -> Result<Proposed<'t>, Unmade> {
    let Description { name, title, .. } = target;

    if !target.places.iter().any(|place| place.scope == scope) {
        let why = match scope {
            Scope::Project => format!(
                "{title} keeps nothing in the folder of a project. Add `--home`, or choose another \
                 target with `--target`"
            ),

            Scope::Home => format!(
                "{title} keeps nothing for all projects. Leave out `--home`, or choose another \
                 target with `--target`"
            ),
        };

        return Err(why.into());
    }

    let reduced = only_for(&blocks, target);
    let misplaced = setup.misplaced(&reduced, target, scope);

    if !misplaced.is_empty() {
        return Err(Unmade::Mistakes(misplaced));
    }

    let targets = Targets::open().map_err(|error| error.to_string())?;

    let installed = targets.usable().0.into_iter().find(|one| one.description.name == *name);
    let installed = installed.ok_or_else(|| format!("the plugin for `{name}` was just removed"))?;
    let plugin = targets.plugin(&installed).map_err(|error| error.to_string())?;

    let proposal = plugin.write(target, scope, &reduced).map_err(|error| match error {
        PluginError::Refused(parts) => Unmade::Mistakes(setup.refused(&reduced, title, &parts)),
        error => format!("the plugin for {title} makes no files: {error}").into(),
    })?;

    Ok(Proposed { target, blocks, proposal, sha256: installed.sha256 })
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
