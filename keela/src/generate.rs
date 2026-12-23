//! Builds the files that a setup needs, for people who look at them or copy them by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use keela_compiler::Setup;
use keela_host::{Generated, Rendered, Targets, home, printable, render, working_folder};
use keela_target::{Block, Description, Omission, Scope, only_for, targets_of};

use crate::report::{Files, GeneratedFile, NeededSecret, Report, count};

const FOLDER: &str = "build";

/// Asks each target for its files, and puts them into a folder that no target reads.
pub fn run(
    setup: &Setup,
    targets: &[&Description],
    is_chosen: bool,
    scope: Scope,
    output: Option<PathBuf>,
    omitted: Vec<Omission>,
    report: &mut Report,
) {
    let output = output.unwrap_or_else(|| PathBuf::from(FOLDER));

    match generate(setup, targets, is_chosen, scope, &output) {
        Ok(files) => {
            report.summary = summary(&files, targets, scope);
            report.files = Some(files);
            report.omitted = omitted;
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

fn generate(
    setup: &Setup,
    targets: &[&Description],
    is_chosen: bool,
    scope: Scope,
    output: &Path,
) -> Result<Files, String> {
    let mut rendered = Vec::new();
    let mut owners = BTreeMap::new();

    for target in targets {
        let is_for =
            |block: &&Block| is_chosen || targets_of(block).contains(&target.name.as_str());
        let blocks: Vec<_> = setup.blocks.iter().filter(is_for).cloned().collect();

        for file in files_of(target, scope, &blocks)? {
            let path = format!("{}/{}", target.name, file.path);

            owners.insert(path.clone(), target.name.clone());
            rendered.push(Rendered { path, ..file });
        }
    }

    Generated::open(output, &rendered, &live(targets))
        .and_then(|folder| folder.put(&rendered))
        .map_err(|error| error.to_string())?;

    let is_left = |block: &&Block| !is_chosen && targets_of(block).is_empty();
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

fn files_of(target: &Description, scope: Scope, blocks: &[Block]) -> Result<Vec<Rendered>, String> {
    let Description { name, title, .. } = target;

    if !target.places.iter().any(|place| place.scope == scope) {
        return Err(match scope {
            Scope::Project => format!(
                "{title} keeps nothing in the folder of a project. Add `--home` to build what a \
                 person has for all projects"
            ),

            Scope::Home => format!("{title} keeps nothing for all projects. Leave out `--home`"),
        });
    }

    let targets = Targets::open().map_err(|error| error.to_string())?;

    let installed = targets.usable().0.into_iter().find(|one| one.description.name == *name);
    let installed = installed.ok_or_else(|| format!("the plugin for `{name}` was just removed"))?;
    let plugin = targets.plugin(&installed).map_err(|error| error.to_string())?;

    let outputs = plugin
        .write(target, scope, &only_for(blocks, target))
        .map_err(|error| format!("the plugin for {title} makes no files: {error}"))?;

    Ok(render(&outputs, |secret| format!("${{{secret}}}")))
}

/// Where the targets read their files in this project and in the home of the user.
fn live(targets: &[&Description]) -> Vec<PathBuf> {
    let places = targets.iter().flat_map(|target| &target.places);

    places
        .filter_map(|place| {
            let folder = match place.scope {
                Scope::Project => working_folder().ok(),
                Scope::Home => home(),
            };

            folder.map(|folder| folder.join(&place.path))
        })
        .collect()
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
