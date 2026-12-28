//! The file of settings: permissions, plugins, and everything with one value.
//!
//! See <https://code.claude.com/docs/en/settings-reference>. The hooks in it have a module of their own.

use keela_target::{Block, Field, Refused, Scope, Value};

use crate::describe::NAME;
use crate::options::{self, SETTINGS};
use crate::rules::{self, LISTS};
use crate::values::{entries, field, get, list, option, option_texts, part, text, texts};

/// Where plugins come from that Claude Code knows by itself.
const OFFICIAL: &str = "claude-plugins-official";

/// What stands behind a plugin that is turned off.
const OFF: &str = "=off";

/// The variable that keeps Claude Code from updating itself.
const NO_UPDATES: &str = "DISABLE_UPDATES";

/// One value in the file, or one more in a list there.
pub enum Setting {
    Entry(Vec<String>, Value),
    Item(Vec<String>, Value),
    /// One value that only this person can have, in a project.
    Local(Vec<String>, Value),
}

fn key(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// All settings of a setup, without its hooks.
pub fn write(scope: Scope, setup: &Block) -> Result<Vec<Setting>, Refused> {
    let mut found = Vec::new();

    if let Some(model) = setup.field("model") {
        found.push(Setting::Entry(key(&["model"]), model.value.clone()));
    }

    for (name, value) in options::write(&SETTINGS, setup) {
        let is_home_only = matches!(value.as_text(), Some("auto" | "bypassPermissions"));

        // See <https://code.claude.com/docs/en/settings-reference#permissions-defaultmode>.
        if name == "permissions.defaultMode" && scope == Scope::Project && is_home_only {
            return Err(Refused::field(
                "claude_code.permission_mode",
                format!(
                    "Claude Code does not let a project choose the `permission_mode` {:?}. Take it out, or apply \
                     the setup with `--home`",
                    value.as_text().unwrap_or_default()
                ),
            ));
        }

        found.push(Setting::Entry(name.split('.').map(str::to_owned).collect(), value));
    }

    if let Some(command) = option(setup, "status_line") {
        let value =
            vec![("type".to_owned(), text("command")), ("command".to_owned(), command.clone())];

        found.push(Setting::Entry(key(&["statusLine"]), Value::Map(value)));
    }

    for (name, value) in option(setup, "environment").map(entries).unwrap_or_default() {
        let key = key(&["env", name]);

        // People commit the settings of a project, and Claude Code fills in no variable there.
        found.push(match (scope, value) {
            (Scope::Project, Value::Secret(_)) => Setting::Local(key, value.clone()),
            _ => Setting::Entry(key, value.clone()),
        });
    }

    // It would put another version in the place of the one that Keela installed. This variable is for everybody who
    // brings it to people their own way: <https://code.claude.com/docs/en/setup#disable-auto-updates>.
    let has_own = option(setup, "environment")
        .map(entries)
        .is_some_and(|all| all.iter().any(|(name, _)| name == NO_UPDATES));

    if scope == Scope::Home && option(setup, "version").is_some() && !has_own {
        found.push(Setting::Entry(key(&["env", NO_UPDATES]), text("1")));
    }

    for (permission, name, own) in LISTS {
        let shared = setup.field(permission).and_then(|field| field.value.as_block());

        let mut all = shared
            .map(|shared| rules::write(scope, &setup.name, shared))
            .transpose()?
            .unwrap_or_default();

        all.extend(option_texts(setup, own));

        found.extend(
            all.into_iter().map(|rule| Setting::Item(key(&["permissions", name]), text(rule))),
        );
    }

    let folders = option_texts(setup, "additional_directories").into_iter();

    found.extend(
        folders.map(|one| Setting::Item(key(&["permissions", "additionalDirectories"]), text(one))),
    );

    for plugin in option_texts(setup, "plugins") {
        let (plugin, is_on) = match plugin.strip_suffix(OFF) {
            Some(plugin) => (plugin, false),
            None => (plugin.as_str(), true),
        };

        let whole = if plugin.contains('@') { plugin } else { &format!("{plugin}@{OFFICIAL}") };

        found.push(Setting::Entry(key(&["enabledPlugins", whole]), Value::Bool(is_on)));
    }

    for text in option_texts(setup, "marketplaces") {
        let (name, source) = marketplace(&text)?;
        let value = Value::Map(vec![("source".to_owned(), source)]);

        found.push(Setting::Entry(key(&["extraKnownMarketplaces", &name]), value));
    }

    Ok(found)
}

/// The name and the source of a marketplace. See
/// <https://code.claude.com/docs/en/settings-reference#marketplace-source-types>.
fn marketplace(whole: &str) -> Result<(String, Value), Refused> {
    let is_name = |name: &str| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };

    // An address can have a `=` further on.
    let (name, source) = match whole.split_once('=').filter(|(name, _)| is_name(name)) {
        Some((name, source)) => (name, source),

        None => {
            let end = whole.trim_end_matches(['/', '\\']).trim_end_matches(".git");

            (end.rsplit(['/', '\\', ':']).next().unwrap_or_default(), whole)
        }
    };

    if !is_name(name) || source.trim().is_empty() {
        return Err(Refused::field(
            "claude_code.marketplaces",
            format!("{whole:?} is no marketplace. Write it as in `\"team=owner/repository\"`"),
        ));
    }

    let is_address = source.contains("://") || source.starts_with("git@");
    let is_file = source.ends_with(".json");

    let is_repository = !source.starts_with(['.', '/', '~'])
        && source.split('/').count() == 2
        && source.split('/').all(is_name);

    let (kind, key) = match (is_address, is_file) {
        (true, true) => ("url", "url"),
        (true, false) => ("git", "url"),
        (false, _) if is_repository => ("github", "repo"),
        (false, true) => ("file", "path"),
        (false, false) => ("directory", "path"),
    };

    let source = vec![("source".to_owned(), text(kind)), (key.to_owned(), text(source))];

    Ok((name.to_owned(), Value::Map(source)))
}

/// The fields of a setup that the settings give. What no field can say goes to `left`, by its key.
pub fn read(scope: Scope, settings: &Value, left: &mut Vec<(String, String)>) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut own = Vec::new();
    let mut odd = Vec::new();

    let mut miss = |key: String, why: &str| left.push((key, why.to_owned()));

    match get(settings, "model") {
        Some(Value::Text(model)) => fields.push(field("model", text(model.as_str()))),
        Some(_) => odd.push("model".to_owned()),

        None => {}
    }

    own.extend(options::read(&SETTINGS, settings, &mut odd));

    for (permission, name, option) in LISTS {
        let Some(found) = get(settings, "permissions").and_then(|all| get(all, name)) else {
            continue;
        };

        let Some(rules) = texts(found) else {
            odd.push(format!("permissions.{name}"));
            continue;
        };

        let (found, rest) = rules::read(scope, permission, rules);

        fields.extend(part(permission, found));

        if !rest.is_empty() {
            own.push(field(option, list(rest)));
        }
    }

    if let Some(folders) =
        get(settings, "permissions").and_then(|all| get(all, "additionalDirectories"))
    {
        match texts(folders) {
            Some(folders) => own.push(field("additional_directories", list(folders))),
            None => odd.push("permissions.additionalDirectories".to_owned()),
        }
    }

    if let Some(line) = get(settings, "statusLine") {
        let is_command = get(line, "type").and_then(Value::as_text) == Some("command");

        match get(line, "command").filter(|command| is_command && command.as_text().is_some()) {
            Some(command) => own.push(field("status_line", command.clone())),
            None => odd.push("statusLine".to_owned()),
        }

        for (name, _) in
            entries(line).iter().filter(|(name, _)| !matches!(&**name, "type" | "command"))
        {
            miss(format!("statusLine.{name}"), NOTHING);
        }
    }

    if let Some(variables) = get(settings, "env") {
        if entries(variables).iter().all(|(_, value)| value.as_text().is_some()) {
            own.push(field("environment", variables.clone()));
        } else {
            odd.push("env".to_owned());
        }
    }

    let plugins = get(settings, "enabledPlugins").map(entries).unwrap_or_default();

    for key in ["enabledPlugins", "extraKnownMarketplaces"] {
        if get(settings, key).is_some_and(|value| !matches!(value, Value::Map(_))) {
            odd.push(key.to_owned());
        }
    }

    let mut named = Vec::new();

    for (plugin, is_on) in plugins {
        match is_on {
            Value::Bool(true) => named.push(plugin.clone()),
            Value::Bool(false) => named.push(format!("{plugin}{OFF}")),
            _ => odd.push(format!("enabledPlugins.{plugin}")),
        }
    }

    if !named.is_empty() {
        own.push(field("plugins", list(named)));
    }

    let mut places = Vec::new();

    for (name, value) in get(settings, "extraKnownMarketplaces").map(entries).unwrap_or_default() {
        let address = get(value, "source").and_then(|source| {
            ["repo", "url", "path"].iter().find_map(|key| get(source, key)?.as_text())
        });

        let whole = format!("{name}={}", address.unwrap_or_default());

        // It can also have a branch or headers, and somebody else would get other plugins without them.
        let is_same = marketplace(&whole).is_ok_and(|(_, source)| {
            matches!(entries(value), [(key, found)] if key == "source" && is_equal(found, &source))
        });

        if is_same {
            places.push(whole);
        } else {
            miss(
                format!("extraKnownMarketplaces.{name}"),
                "a setup only has the address of a marketplace, and this one has more",
            );
        }
    }

    if !places.is_empty() {
        own.push(field("marketplaces", list(places)));
    }

    for key in unknown(settings) {
        // It is the older form, and turns both off. See
        // <https://code.claude.com/docs/en/settings-reference#includecoauthoredby>.
        let is_off =
            key == "includeCoAuthoredBy" && get(settings, &key) == Some(&Value::Bool(false));

        let why = if is_off {
            "it is an older setting. Write `commit_attribution = \"\"` and `pull_request_attribution = \"\"` instead"
        } else {
            reason(&key)
        };

        miss(key, why);
    }

    for key in odd {
        miss(key, "it is not what Claude Code takes there");
    }

    fields.extend(part(NAME, own));
    fields
}

pub const NOTHING: &str = "a setup has nothing for this setting";

/// Settings with a command that Claude Code runs by itself.
const COMMANDS: [&str; 11] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "customHeadersHelper",
    "fileSuggestion",
    "gcpAuthRefresh",
    "otelHeadersHelper",
    "policyHelper",
    "processWrapper",
    "sshHostCommands",
    "subagentStatusLine",
];

/// Settings that have a say in what can run, and in who is asked before it does.
const LIMITS: [&str; 27] = [
    "allowedHttpHookUrls",
    "allowedMcpServers",
    "appendPlugins",
    "autoMode",
    "crossSessionInbound",
    "deniedMcpServers",
    "disableAllHooks",
    "disableAutoMode",
    "disableBundledSkills",
    "disableClaudeAiConnectors",
    "disableRemoteControl",
    "disableRemotePreviewScripts",
    "disableSkillShellExecution",
    "disabledMcpjsonServers",
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "httpHookAllowedEnvVars",
    "isolatePeerMachines",
    "prependPlugins",
    "skillOverrides",
    "skipAutoPermissionPrompt",
    "skipDangerousModePermissionPrompt",
    "skipWebFetchPreflight",
    "syncClaudeAiPlugins",
    "syncClaudeAiSkills",
    "useAutoModeDuringPlan",
    "worktree",
];

/// Settings that send the work of a person to another place, or let it be steered from there.
const ELSEWHERE: [&str; 5] =
    ["forceLoginGatewayUrl", "modelOverrides", "remote", "remoteControlAtStartup", "sshConfigs"];

/// Settings that change what Claude is told from the start.
const TOLD: [&str; 4] =
    ["autoMemoryDirectory", "claudeMd", "claudeMdExcludes", "includeGitInstructions"];

/// Settings that hold back who can sign in.
const SIGN_IN: [&str; 2] = ["forceLoginMethod", "forceLoginOrgUUID"];

/// Why nothing reads a setting. One that matters for safety says so, and is never only counted.
fn reason(key: &str) -> &'static str {
    let is_limit =
        LIMITS.contains(&key) || key.starts_with("sandbox.") || key.starts_with("permissions.");

    if COMMANDS.contains(&key) {
        "it runs a command, and a setup only has those of hooks, servers, and the status line"
    } else if is_limit {
        "it has a say in what can run or what people are asked, and a setup has nothing for it"
    } else if ELSEWHERE.contains(&key) {
        "it says where the work goes or who can reach it, and a setup has nothing for it"
    } else if TOLD.contains(&key) {
        "it changes which instructions Claude gets, and a setup only has its own"
    } else if SIGN_IN.contains(&key) {
        "it says how people sign in, and a setup has nothing for it"
    } else if key == "pluginConfigs" {
        "it has the answers that plugins got, which can be private"
    } else {
        NOTHING
    }
}

/// The settings that nothing here reads.
fn unknown(settings: &Value) -> Vec<String> {
    const READ: [&str; 8] = [
        // It only names the schema for editors.
        "$schema",
        "model",
        "hooks",
        "statusLine",
        "env",
        "enabledPlugins",
        "extraKnownMarketplaces",
        "permissions.additionalDirectories",
    ];

    let is_known = |key: &str| {
        let list = key.strip_prefix("permissions.");

        READ.contains(&key)
            || SETTINGS.iter().any(|own| own.key == key)
            || LISTS.iter().any(|(_, name, _)| list == Some(name))
    };

    let mut found = Vec::new();

    for (name, value) in entries(settings) {
        let has_inner =
            SETTINGS.iter().any(|own| own.key.split_once('.').is_some_and(|(a, _)| a == name));

        match value {
            Value::Map(inner) if has_inner => {
                found.extend(inner.iter().map(|(inner, _)| format!("{name}.{inner}")));
            }

            _ => found.push(name.clone()),
        }
    }

    found.retain(|key| !is_known(key));
    found
}

/// Whether two maps say the same in any order.
fn is_equal(one: &Value, other: &Value) -> bool {
    let (one, other) = (entries(one), entries(other));

    one.len() == other.len() && one.iter().all(|entry| other.contains(entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marketplace_is_known_by_its_address() {
        for (whole, name, kind, key, source) in [
            ("team=acme/plugins", "team", "github", "repo", "acme/plugins"),
            ("acme/plugins", "plugins", "github", "repo", "acme/plugins"),
            ("https://x.com/a/tools.git", "tools", "git", "url", "https://x.com/a/tools.git"),
            ("t=git@x.com:a/b.git", "t", "git", "url", "git@x.com:a/b.git"),
            ("t=https://x.com/m.json", "t", "url", "url", "https://x.com/m.json"),
            ("t=./tools", "t", "directory", "path", "./tools"),
            ("t=C:\\tools\\m.json", "t", "file", "path", "C:\\tools\\m.json"),
        ] {
            let wanted =
                Value::Map(vec![("source".to_owned(), text(kind)), (key.to_owned(), text(source))]);

            assert_eq!(marketplace(whole).unwrap(), (name.to_owned(), wanted));
        }

        assert_eq!(
            marketplace("a b").unwrap_err().to_string(),
            "\"a b\" is no marketplace. Write it as in `\"team=owner/repository\"`"
        );
    }
}
