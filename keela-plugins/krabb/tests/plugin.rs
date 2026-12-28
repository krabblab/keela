//! The plugin as Keela uses it: a program that answers questions.

use std::collections::HashMap;
use std::path::Path;

use keela_host::{Fixtures, Plugin, examine, gather};
use keela_target::{Block, Description, Scope, hide, is_faithful, source};
use keela_types::{Project, checked, is_taken};

fn plugin() -> Plugin {
    Plugin::new(env!("CARGO_BIN_EXE_keela-plugin-krabb"), Vec::new())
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
    assert_eq!(requirements.len(), 15);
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

/// An export as a file of Keela makes the same files as the export itself.
#[test]
fn a_file_of_keela_says_what_was_exported() {
    let plugin = plugin();
    let description = plugin.describe().unwrap();

    for (name, scope) in [
        ("family/home", Scope::Home),
        ("itself/project", Scope::Project),
        ("strangers/project", Scope::Project),
        ("newer/home", Scope::Home),
        ("reference/home", Scope::Home),
        ("schema/home", Scope::Home),
    ] {
        let found = gather(&folder().join(name), &description, scope).unwrap();
        let mut blocks = plugin.export(&description, scope, found.files).unwrap().blocks;

        hide(&mut blocks, &description.name);

        let text = source(&blocks, &description.name, |word| is_taken(word) || word == "krabb");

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

const PAGE: &str = include_str!("../../../keela-handbook/targets/krabb.md");

/// The page about this target has setups that work, and the one with people is only for the home.
#[test]
fn the_examples_in_the_handbook_can_be_written() {
    let plugin = plugin();
    let description = plugin.describe().unwrap();

    let examples = PAGE
        .split("```keela\n")
        .skip(1)
        .map(|rest| compiled(rest.split_once("```").unwrap().0.to_owned(), &description));

    let [machine, anywhere, home] = <[_; 3]>::try_from(examples.collect::<Vec<_>>()).unwrap();

    assert_eq!(description.version_for(&machine), Ok(Some("latest")));
    assert_eq!(plugin.write(&description, Scope::Home, &machine).unwrap().outputs.len(), 3);

    for (scope, setups) in
        [(Scope::Project, &anywhere), (Scope::Home, &anywhere), (Scope::Home, &home)]
    {
        assert_eq!(plugin.write(&description, scope, setups).unwrap().outputs.len(), 3);
    }

    let why = plugin.write(&description, Scope::Project, &home).unwrap_err().to_string();

    assert!(why.contains("no project can have `owner`"), "{why}");

    for option in &description.options {
        let row = format!("| `{}` | `{}` | ", option.of, option.name);
        let row = PAGE.lines().find(|line| line.starts_with(&row));

        assert!(
            row.is_some_and(|row| row.contains(&option.note)),
            "the page is behind: {option:?}"
        );
    }
}

/// Krabb 0.1.4 cannot write to a name without a folder, and its backup leaves programs out by itself.
#[test]
fn the_commands_in_the_handbook_work_with_krabb() {
    let commands: Vec<_> =
        PAGE.lines().map(str::trim).filter(|line| line.starts_with("krabb ")).collect();

    let of = |begin: &str| -> Vec<_> {
        commands.iter().copied().filter(|line| line.starts_with(begin)).collect()
    };

    assert_eq!(
        of("krabb export"),
        ["krabb export --path ./Krabbfile", "krabb export --path ./krabb-now.toml"]
    );

    assert_eq!(of("krabb backup create"), ["krabb backup create --offline"]);

    // Without a name, Krabb 0.1.4 takes a `Krabfile` that lies beside it.
    for begin in ["krabb validate", "krabb import"] {
        let found = of(begin);

        assert!(!found.is_empty(), "{begin}");
        assert!(found.iter().all(|line| line.contains("--path Krabbfile")), "{found:?}");
    }
}

/// Nothing else tells a person about these, because Keela only sees what a setup says.
#[test]
fn the_page_says_what_keela_cannot_see() {
    let page = PAGE.split_whitespace().collect::<Vec<_>>().join(" ");

    for said in [
        "It says nothing about one that is installed and not in the file",
        "Krabb takes every direct message that the plugin of such a channel hands over",
        "web search of the provider, and answers with what Krabb remembers from the whole channel",
        "Krabb 0.1.4 takes a `Krabfile` that lies beside it",
        "A channel that a later Krabb brings is not among them",
    ] {
        assert!(page.contains(said), "{said}");
    }
}

/// Keela shows these after an apply, so the page has to say the same.
#[test]
fn the_page_has_the_commands_that_keela_shows() {
    let plugin = plugin();

    let description = plugin.describe().unwrap();
    let text = "pub setup crab { targets = [krabb], model = \"gpt-5.5\" }\n";
    let blocks = compiled(text.to_owned(), &description);

    for command in plugin.write(&description, Scope::Project, &blocks).unwrap().commands {
        let line = command.line();

        assert!(PAGE.lines().any(|one| one.trim().starts_with(&line)), "{line}");
        assert_eq!(command.words[0], "krabb");
    }

    let hiding: Vec<_> = description.hiding.iter().map(|one| (&*one.path, &*one.hides)).collect();

    assert_eq!(hiding, [("Krabfile", "Krabbfile"); 2]);
    assert_eq!(description.programs, ["krabb"]);
}

/// An import takes whatever is in the file, so a person has to look first, in a way that a script can use.
#[test]
fn the_page_checks_the_file_before_it_is_imported() {
    let check = PAGE.find("\n   keela plan --check krabb.keela\n").unwrap();

    let import = PAGE.find("\n   krabb import --path Krabbfile --force\n").unwrap();

    assert!(check < import);
}
