//! The settings with one value, in the configuration or in a profile.
//!
//! See <https://learn.chatgpt.com/docs/config-file/config-reference>.

use keela_target::values::{entries, field, get, part, text};
use keela_target::{Block, Field, Scope, Value};

use crate::describe::NAME;
use crate::options::{self, SETTINGS};

pub const NOTHING: &str = "a setup has nothing for this setting";

const SENT: &str = "it says where the work of a person is sent, and a setup has nothing for it";
const TOLD: &str = "it changes the instructions that Codex gets, and a setup only has `AGENTS.md`";
const SANDBOX: &str = "it changes the sandbox, and a setup has nothing for this part of it";

const SIGN_IN: &str =
    "it says how people sign in or where their keys are, and a setup has nothing for it";

const REPORTED: &str = "it says what OpenAI hears about the work, and a setup has nothing for it";

/// Settings that no setup has for a reason that is not obvious.
const REASONS: [(&str, &str); 45] = [
    ("projects", "it says which folders this person trusts, and no setup can say that for them"),
    (
        "profiles",
        "Codex no longer reads them. Move each to a file `~/.codex/NAME.config.toml` of its own",
    ),
    ("profile", "Codex no longer reads it. Start Codex with `--profile NAME` instead"),
    ("notify", "it runs a command, and a setup only has those of hooks and servers"),
    (
        "developer_instructions",
        "the instructions of a setup go to `AGENTS.md`. Move the text there first",
    ),
    (
        "default_permissions",
        "it chooses a permission profile, which a setup has nothing for. Codex does not mix one with `sandbox_mode`",
    ),
    ("permissions", "they are permission profiles, which a setup has nothing for"),
    ("model_providers", "it says where models come from, and can have keys"),
    ("features", "it turns parts of Codex on and off, and some of them hold it back"),
    ("shell_environment_policy", "it says which variables commands get, and can have secrets"),
    ("otel", "it says where records of the work go, and can have keys"),
    ("plugins", "they can bring servers, hooks, and skills, and a setup has nothing for them"),
    ("marketplaces", "they say where plugins come from, and a setup has nothing for them"),
    ("apps", "they have tools with approvals of their own, which a setup has nothing for"),
    ("auto_review", "it says how a model answers in the place of a person"),
    ("browser_use", "it says what Codex can do in a browser without a question"),
    ("computer_use", "it says what Codex can do on this computer without a question"),
    (
        "desktop",
        "it can have commands that open files, and a setup only has those of hooks and servers",
    ),
    ("openai_base_url", SENT),
    ("chatgpt_base_url", SENT),
    ("model_provider", SENT),
    ("experimental_realtime_webrtc_call_base_url", SENT),
    ("experimental_realtime_ws_base_url", SENT),
    ("model_instructions_file", TOLD),
    ("model_catalog_json", TOLD),
    ("instructions", TOLD),
    ("compact_prompt", TOLD),
    ("experimental_compact_prompt_file", TOLD),
    ("include_permissions_instructions", TOLD),
    ("experimental_realtime_start_instructions", TOLD),
    ("experimental_realtime_ws_backend_prompt", TOLD),
    ("experimental_realtime_ws_startup_context", TOLD),
    ("windows", SANDBOX),
    ("allow_symlinked_codex_home", SANDBOX),
    ("cli_auth_credentials_store", SIGN_IN),
    ("forced_login_method", SIGN_IN),
    ("forced_chatgpt_workspace_id", SIGN_IN),
    ("mcp_oauth_credentials_store", SIGN_IN),
    ("mcp_oauth_callback_url", SIGN_IN),
    ("mcp_enterprise_managed_auth", SIGN_IN),
    ("analytics", REPORTED),
    ("feedback", REPORTED),
    ("skills", "it says which skills are on, and a setup only has skills of its own"),
    ("notice", "it can hide warnings, and a setup has nothing for them"),
    ("agents", "each agent that a setup can hold has a file of its own in `.codex/agents/`"),
];

/// What Codex does not read in the configuration of a project. See
/// <https://learn.chatgpt.com/docs/config-file/config-advanced#project-config-files-codexconfigtoml>.
const NOT_IN_PROJECTS: [&str; 12] = [
    "openai_base_url",
    "chatgpt_base_url",
    "apps_mcp_product_sku",
    "responses_api_metadata",
    "model_provider",
    "model_providers",
    "notify",
    "profile",
    "profiles",
    "experimental_realtime_webrtc_call_base_url",
    "experimental_realtime_ws_base_url",
    "otel",
];

/// All settings of a setup, each with the names that lead to it.
pub fn write(scope: Scope, setup: &Block) -> Result<Vec<(Vec<String>, Value)>, String> {
    let model = setup.field("model").map(|field| (vec!["model".to_owned()], field.value.clone()));

    Ok(model.into_iter().chain(options::write(scope, &SETTINGS, setup)?).collect())
}

/// The fields of a setup that a file gives. What no field can say goes to `left`, by its key.
pub fn read(
    scope: Scope,
    profile: Option<&str>,
    settings: &Value,
    left: &mut Vec<(String, String)>,
) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut own = Vec::new();

    match get(settings, "model") {
        Some(model @ Value::Text(_)) => fields.push(field("model", model.clone())),
        Some(_) => left.push(("model".to_owned(), "it is no text".to_owned())),

        None => {}
    }

    own.extend(profile.map(|name| field(options::PROFILE.name, text(name))));
    own.extend(options::read(scope, &SETTINGS, settings, left));

    for key in unknown(settings, profile.is_some()) {
        let why = reason(scope, &key).to_owned();

        left.push((key, why));
    }

    fields.extend(part(NAME, own));
    fields
}

/// Why nothing reads a setting, when there is more to say than that. It counts for the file of an agent, too.
pub fn risk(key: &str) -> Option<&'static str> {
    REASONS.iter().find(|(name, _)| *name == key).map(|(_, why)| *why)
}

fn reason(scope: Scope, key: &str) -> &'static str {
    if scope == Scope::Project && NOT_IN_PROJECTS.contains(&key) {
        return "Codex does not read it in a project";
    }

    risk(key).unwrap_or(NOTHING)
}

/// The settings that nothing here reads.
fn unknown(settings: &Value, is_profile: bool) -> Vec<String> {
    let is_known = |key: &str| {
        matches!(key, "model" | "mcp_servers" | "hooks")
            || is_profile && key == "developer_instructions"
            || SETTINGS.iter().any(|own| own.key == key)
    };

    let has_inner = |name: &str| {
        SETTINGS.iter().any(|own| own.key.split_once('.').is_some_and(|(table, _)| table == name))
    };

    let mut found = Vec::new();

    for (name, value) in entries(settings) {
        match value {
            Value::Map(inner) if has_inner(name) => {
                found.extend(inner.iter().map(|(inner, _)| format!("{name}.{inner}")));
            }

            _ => found.push(name.clone()),
        }
    }

    found.retain(|key| !is_known(key));
    found
}
