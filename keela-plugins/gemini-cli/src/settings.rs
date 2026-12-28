//! The settings with one value.
//!
//! See <https://geminicli.com/docs/reference/configuration>.

use keela_target::options;
use keela_target::values::{entries, field, get, list, option, texts};
use keela_target::{Block, Field, Refused, Scope, Value};

use crate::describe::NAME;
use crate::instructions::FILE;
use crate::options::{CONTEXT_FILES, SETTINGS};
use crate::variables::look_at;

pub const NOTHING: &str = "a setup has nothing for this setting";

const HOLDS_BACK: &str = "it has a say in what can run or what people are asked, and a setup has nothing for it. \
                          Rules in `.gemini/policies/` can say the same";

/// Whether Gemini CLI looks for a newer version, and whether it installs it. Without npm around it, it takes itself for a
/// program of npm, and would put another one beside the one of Keela.
const UPDATES: [[&str; 2]; 2] =
    [["general", "enableAutoUpdate"], ["general", "enableAutoUpdateNotification"]];

const RUNS: &str = "it runs a command, and a setup only has those of hooks and servers";

const UPDATED: &str = "a setup can only turn it off, and does so when it has a `version`";

const SIGN_IN: &str =
    "it says how people sign in or where their keys are, and a setup has nothing for it";

const EXTENSIONS: &str =
    "extensions can bring servers, hooks, and rules, and a setup has nothing for them";

/// Settings that no setup has for a reason that is not obvious. Each also counts for what is in it.
const REASONS: [(&str, &str); 26] = [
    (
        "policyPaths",
        "it says where rules are, and Gemini CLI does not look into `.gemini/policies/` then",
    ),
    ("adminPolicyPaths", "it says where rules are, and a setup has nothing for it"),
    ("tools.core", HOLDS_BACK),
    ("tools.allowed", HOLDS_BACK),
    ("tools.exclude", HOLDS_BACK),
    ("tools.confirmationRequired", HOLDS_BACK),
    ("tools.sandboxAllowedPaths", "it opens the sandbox, and a setup has nothing for it"),
    ("tools.discoveryCommand", RUNS),
    ("tools.callCommand", RUNS),
    ("mcp.serverCommand", RUNS),
    ("mcp", HOLDS_BACK),
    ("general.preferredEditor", "it says which program opens files here"),
    ("general.enableAutoUpdate", UPDATED),
    ("general.enableAutoUpdateNotification", UPDATED),
    ("security.auth", SIGN_IN),
    (
        "security.folderTrust",
        "it says whether people are asked before a project counts, and a setup cannot say it for them",
    ),
    ("security.allowedExtensions", EXTENSIONS),
    ("security.blockGitExtensions", EXTENSIONS),
    ("security.environmentVariableRedaction", HOLDS_BACK),
    ("security", HOLDS_BACK),
    ("telemetry", "it says where records of the work go, and can have keys"),
    ("billing", "it says who pays for what, and a setup has nothing for it"),
    ("hooksConfig", "it says which hooks are on, and a setup only has hooks of its own"),
    ("skills", "it says which skills are on, and a setup only has skills of its own"),
    (
        "agents",
        "it changes agents that come with Gemini CLI, and a setup only has agents of its own",
    ),
    ("experimental", "it turns on what is not finished, and a setup has nothing for it"),
];

/// All settings of a setup, each with the names that lead to it.
pub fn write(scope: Scope, setup: &Block) -> Result<Vec<(Vec<String>, Value)>, Refused> {
    let model = setup
        .field("model")
        .map(|field| (vec!["model".to_owned(), "name".to_owned()], field.value.clone()));

    let mut all: Vec<_> = model.into_iter().chain(options::write(&SETTINGS, setup)?).collect();

    if scope == Scope::Home && option(setup, NAME, "version").is_some() {
        all.extend(UPDATES.map(|names| (names.map(str::to_owned).into(), Value::Bool(false))));
    }

    let files = option(setup, NAME, CONTEXT_FILES.name).and_then(texts).unwrap_or_default();

    check_files(&files).map_err(|why| {
        Refused::field(CONTEXT_FILES.field(), format!("the setup `{}`: {why}", setup.name))
    })?;

    for (_, value) in &all {
        look_at(value).map_err(|why| format!("the setup `{}`: {why}", setup.name))?;
    }

    Ok(all)
}

/// Gemini CLI reads each of these by itself, also in `~/.gemini`, and sends it to its model. That folder has files with keys.
fn check_files(files: &[String]) -> Result<(), String> {
    let is_plain = |file: &&String| file.ends_with(".md") && !file.contains(['/', '\\', ':']);

    match files.iter().find(|file| !is_plain(file)) {
        Some(file) => Err(format!(
            "`{}` cannot have {file:?}, because Gemini CLI would send a file with this name to its model, also from \
             `~/.gemini`. Use a name that ends in `.md`, without a folder",
            CONTEXT_FILES.name
        )),

        None => Ok(()),
    }
}

/// Whether a setup says itself which files with instructions there are, and leaves out the one that Keela writes.
pub fn hides_instructions(setup: &Block) -> bool {
    let files = option(setup, NAME, CONTEXT_FILES.name).and_then(texts);

    files.is_some_and(|files| !files.iter().any(|file| file == FILE))
}

/// The names of the files with instructions, which can also be a single text.
pub fn context_files(settings: &Value) -> Option<Vec<String>> {
    match get(get(settings, "context")?, "fileName")? {
        Value::Text(file) => Some(vec![file.clone()]),
        files => texts(files),
    }
}

/// Whether some settings hold back tools or servers. Without them, what the rules allow would be more than before.
pub fn has_limits(settings: &Value) -> bool {
    const LIMITS: [(&str, &str); 5] = [
        ("tools", "core"),
        ("tools", "exclude"),
        ("tools", "confirmationRequired"),
        ("mcp", "allowed"),
        ("mcp", "excluded"),
    ];

    LIMITS
        .iter()
        .any(|(group, key)| get(settings, group).and_then(|group| get(group, key)).is_some())
}

/// The model of a setup, and the options that a file gives. What no field can say goes to `left`, by its key.
pub fn read(
    scope: Scope,
    settings: &Value,
    left: &mut Vec<(String, String)>,
) -> (Option<Field>, Vec<Field>) {
    let mut skipped = Vec::new();

    let mut own = options::read(scope, &SETTINGS, settings, &mut skipped);

    // It is no list, and says the same as one.
    if let Some(files) = context_files(settings) {
        skipped.retain(|(key, _)| key != CONTEXT_FILES.key);
        own.retain(|field| field.name != CONTEXT_FILES.name);
        own.insert(0, field(CONTEXT_FILES.name, list(files)));
    }

    let check = |field: &Field| {
        let files = texts(&field.value).filter(|_| field.name == CONTEXT_FILES.name);

        check_files(&files.unwrap_or_default())?;
        look_at(&field.value)
    };

    own.retain(|field| match check(field) {
        Ok(()) => true,

        Err(why) => {
            let key = SETTINGS.iter().find(|own| own.name == field.name).map_or("", |own| own.key);

            left.push((key.to_owned(), why));
            false
        }
    });

    left.append(&mut skipped);

    let model = get(settings, "model").and_then(|model| get(model, "name"));

    let model = model.and_then(|model| {
        if matches!(model, Value::Text(_)) && look_at(model).is_ok() {
            return Some(field("model", model.clone()));
        }

        left.push(("model.name".to_owned(), "it is no name of a model".to_owned()));
        None
    });

    unknown("", settings, left);

    (model, own)
}

/// Names the settings that nothing here reads.
fn unknown(before: &str, settings: &Value, left: &mut Vec<(String, String)>) {
    for (name, value) in entries(settings) {
        let key = format!("{before}{name}");

        // The address of its schema is for editors.
        let is_known = matches!(key.as_str(), "$schema" | "mcpServers" | "hooks" | "model.name")
            || SETTINGS.iter().any(|own| own.key == key);

        if is_known {
            continue;
        }

        let inner = format!("{key}.");
        let has_known = key == "model" || SETTINGS.iter().any(|own| own.key.starts_with(&inner));

        if has_known && matches!(value, Value::Map(_)) {
            unknown(&inner, value, left);
        } else {
            let why = reason(&key).to_owned();

            left.push((key, why));
        }
    }
}

fn reason(key: &str) -> &'static str {
    let is_about = |name: &str| {
        key.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };

    REASONS.iter().find(|(name, _)| is_about(name)).map_or(NOTHING, |(_, why)| *why)
}
