//! The plugin as Keela uses it: a program that answers questions.

use std::collections::HashMap;
use std::path::Path;

use keela_host::{Fixtures, Plugin, examine, gather};
use keela_target::{Block, Description, Scope, abilities, hide, is_faithful, source};
use keela_types::{Project, checked, is_taken};

fn plugin() -> Plugin {
    Plugin::new(env!("CARGO_BIN_EXE_keela-plugin-codex"), Vec::new())
}

fn folder() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures"))
}

#[test]
fn it_meets_every_requirement() {
    let fixtures = Fixtures::open(folder(), false).unwrap();
    let requirements = examine(&plugin(), Some(&fixtures)).unwrap();

    // While coverage is measured, every program leaves such a file where it runs.
    let is_ours = |failure: &String| !failure.starts_with("it wrote `default_");

    let failed: Vec<_> = requirements
        .iter()
        .filter_map(|one| Some((one.name, one.failure.as_ref().filter(|why| is_ours(why))?)))
        .collect();

    assert_eq!(failed, []);
    assert_eq!(requirements.len(), 14);
}

/// The blocks of a file as Keela reads them.
fn compiled(text: String, description: &Description) -> Vec<Block> {
    let files = HashMap::from([("setup".to_owned(), text)]);
    let project = Project::load(&files, "setup").unwrap().for_targets(vec![description.clone()]);

    let checked = checked(&project).unwrap_or_else(|problems| {
        panic!("{:?}", problems.iter().map(|one| project.describe(one)).collect::<Vec<_>>())
    });

    let setup = keela_compiler::setup(&checked)
        .unwrap()
        .unwrap_or_else(|problem| panic!("{:?}", project.describe(&problem)));

    let (mistakes, omitted) = setup.verify(project.targets());

    assert!(
        mistakes.is_empty(),
        "{:?}",
        mistakes.iter().map(|one| project.describe(one)).collect::<Vec<_>>()
    );

    assert_eq!(omitted.len(), 0);

    setup.blocks
}

/// Whoever agrees to the setup of a project sees everything in it that takes a question or the sandbox away.
#[test]
fn a_project_shows_each_setting_that_loosens_a_guard() {
    let plugin = plugin();
    let description = plugin.describe().unwrap();

    let options = [
        "approval_policy = \"never\"",
        "approvals_reviewer = \"auto_review\"",
        "sandbox_mode = \"danger-full-access\"",
        "network_access = true",
        "writable_roots = [\"/\"]",
    ];

    let setup = format!(
        "pub setup team {{\n  targets = [codex]\n\n  codex {{\n    {}\n  }}\n}}\n",
        options.join("\n    ")
    );

    let blocks = compiled(setup, &description);

    assert!(plugin.write(&description, Scope::Project, &blocks).is_ok());

    let shown: Vec<_> = abilities(&blocks, &description).into_iter().map(|one| one.name).collect();

    assert_eq!(
        shown,
        [
            "setup team approval_policy",
            "setup team approvals_reviewer",
            "setup team network_access",
            "setup team sandbox_mode",
            "setup team writable_roots",
        ]
    );
}

/// An export as a file of Keela makes the same files as the export itself.
#[test]
fn a_file_of_keela_says_what_was_exported() {
    let plugin = plugin();
    let description = plugin.describe().unwrap();

    for (name, scope) in [
        ("team/project", Scope::Project),
        ("approvals/project", Scope::Project),
        ("servers/home", Scope::Home),
        ("person/home", Scope::Home),
    ] {
        let found = gather(&folder().join(name), &description, scope).unwrap();
        let mut blocks = plugin.export(&description, scope, found.files).unwrap().blocks;

        hide(&mut blocks, &description.name);

        let text = source(&blocks, &description.name, |word| is_taken(word) || word == "codex");

        let again = compiled(text, &description);

        assert!(is_faithful(&blocks, &again), "{name}");

        let write = |blocks: &[Block]| {
            let mut outputs = plugin.write(&description, scope, blocks).unwrap().outputs;

            // A file has its blocks in an order of its own.
            outputs.sort_by_key(|output| serde_json::to_string(output).unwrap());
            outputs
        };

        assert_eq!(write(&blocks), write(&again), "{name}");
    }
}

/// The page about this target has setups that work.
#[test]
fn the_examples_in_the_handbook_can_be_written() {
    let page = include_str!("../../../keela-handbook/targets/codex.md");

    let plugin = plugin();
    let description = plugin.describe().unwrap();

    let examples = page
        .split("```keela\n")
        .skip(1)
        .map(|rest| compiled(rest.split_once("```").unwrap().0.to_owned(), &description));

    let [machine, shop, profile] = <[_; 3]>::try_from(examples.collect::<Vec<_>>()).unwrap();

    assert_eq!(description.version_for(&machine), Ok(Some("latest")));
    assert_eq!(plugin.write(&description, Scope::Home, &machine).unwrap().outputs.len(), 1);

    for scope in [Scope::Project, Scope::Home] {
        assert_eq!(plugin.write(&description, scope, &shop).unwrap().outputs.len(), 9);
    }

    let outputs = plugin.write(&description, Scope::Home, &profile).unwrap().outputs;

    assert!(outputs.iter().all(|output| output.path() == ".codex/deep_review.config.toml"));
    assert!(plugin.write(&description, Scope::Project, &profile).is_err());

    for option in &description.options {
        let row = format!("| `{}` | `{}` | ", option.of, option.name);
        let row = page.lines().find(|line| line.starts_with(&row));

        assert!(
            row.is_some_and(|row| row.contains(&option.note)),
            "the page is behind: {option:?}"
        );
    }
}
