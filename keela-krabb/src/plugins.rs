//! The plugins that an import installs.
//!
//! Krabb compares each with what it gets, and refuses the import when something differs. Which versions there
//! are changes with every release, so nothing here knows them.
//! See <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/krabfile.md#schema>.

use keela_target::values::{field, get, list, option, text, texts};
use keela_target::{Block, Field, Scope, Value, is_suspect};

use crate::describe::NAME;
use crate::options::{PLUGIN, is_id};

/// The official index, whose plugins Krabb gets with a checksum.
const INDEX: &str = "index:";

/// What Krabb records where there is no commit.
const LOCAL: &str = "local";

/// The plugin of a setup, with its ID.
pub fn write(scope: Scope, setup: &Block) -> Result<Option<(String, Value)>, String> {
    let word = |name: &str| {
        let text = option(setup, NAME, name).and_then(Value::as_text);

        text.filter(|text| !text.trim().is_empty())
    };

    let Some(id) = word("plugin") else {
        let lost = PLUGIN.iter().find(|own| option(setup, NAME, own.name).is_some());

        return match lost {
            Some(own) => Err(format!(
                "`{}` of the setup `{}` is about a plugin. Say which one, as in `plugin = \"telegram\"`",
                own.name, setup.name
            )),

            None => Ok(None),
        };
    };

    if !is_id(id) {
        return Err(format!(
            "{id:?} is no ID of a plugin. Those have small letters, digits, and `-`"
        ));
    }

    let needed = |name: &str, how: String| {
        word(name).ok_or_else(|| {
            format!("the plugin `{id}` needs `{name}`, because Krabb installs nothing else. {how}")
        })
    };

    let version = needed(
        "plugin_version",
        format!(
            "Where it is installed, `krabb export` writes its version, and `krabb plugin versions {id}` lists all"
        ),
    )?;

    if !is_version(version) {
        return Err(format!(
            "`plugin_version` of the plugin `{id}` is no version. Write one as in \"0.1.0\", without anything else"
        ));
    }

    let from = needed(
        "plugin_source",
        format!(
            "Write `index:{id}` for the official one. Where it is installed, `krabb export` writes its source"
        ),
    )?;

    let source = source(scope, id, version, from)?;
    let is_official = source.starts_with(INDEX);

    let revision = match word("plugin_revision") {
        Some(revision) => revision,
        None if is_official => LOCAL,

        None => {
            return Err(format!(
                "the plugin `{id}` needs `plugin_revision`, because it is not from the official index. Write its \
                 commit, or `local` for a folder"
            ));
        }
    };

    if !is_revision(revision) {
        return Err(format!(
            "`plugin_revision` of the plugin `{id}` is no commit, branch, or tag. Write its commit, or `local` for a \
             folder"
        ));
    }

    let can = option(setup, NAME, "plugin_capabilities").and_then(texts).unwrap_or_default();

    if can.is_empty() {
        return Err(format!(
            "the plugin `{id}` needs `plugin_capabilities`, because Krabb refuses one that can do something else. \
             Where it is installed, `krabb export` writes them, and `krabb plugin list` shows them"
        ));
    }

    let entry = |name: &str, value| (name.to_owned(), value);

    let entries = vec![
        entry("id", text(id)),
        entry("source", text(source)),
        entry("revision", text(revision)),
        entry("version", text(version)),
        entry("capabilities", list(can)),
    ];

    Ok(Some((id.to_owned(), Value::Map(entries))))
}

/// Where the plugin is from, as Krabb takes it.
fn source(scope: Scope, id: &str, version: &str, from: &str) -> Result<String, String> {
    // Krabb would look for a folder with such a name beside the file, which nobody means.
    let is_bare = !from.contains(['/', '\\', ':', '.']);
    let from = if is_bare { format!("{INDEX}{from}") } else { from.to_owned() };

    // First of all, because what stands there can be a secret, and the other messages show the source.
    if from.split_once('#').is_some_and(|(_, checksum)| !is_checksum(checksum)) {
        return Err(format!(
            "the source of the plugin `{id}` has something behind `#` that is no checksum. Krabb takes `#sha256=` and \
             64 digits there, and nothing else"
        ));
    }

    if let Some(official) = from.strip_prefix(INDEX) {
        let (name, pinned) = official.split_once('@').unwrap_or((official, version));

        if (name, pinned) != (id, version) {
            return Err(format!(
                "the source {from:?} is not the plugin `{id}` in its version {version:?}. Write `{INDEX}{id}`"
            ));
        }

        return Ok(from);
    }

    if scope == Scope::Project {
        return Err(format!(
            "no project can have the plugin `{id}` from {}, because it runs with all rights of the person who \
             imports it. Take it from the official index with `{INDEX}{id}`, or apply the setup with `--home`",
            if has_secret(&from) { "there".to_owned() } else { format!("{from:?}") }
        ));
    }

    if has_secret(&from) {
        return Err(format!(
            "the source of the plugin `{id}` looks like it has a secret in it, and the file is plain text. Take it \
             out, and let Git ask for it"
        ));
    }

    Ok(from)
}

fn is_checksum(text: &str) -> bool {
    let digits = text.strip_prefix("sha256=").unwrap_or_default();

    digits.len() == 64 && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

/// Krabb makes the address of a plugin out of it, so nothing that leads elsewhere can be in it.
fn is_version(text: &str) -> bool {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || ".+-".contains(letter);

    text.starts_with(|first: char| first.is_ascii_alphanumeric())
        && text.chars().all(is_part)
        && !text.contains("..")
}

/// Git would take one that begins with `-` for an option.
fn is_revision(text: &str) -> bool {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "._/-".contains(letter);

    text.starts_with(|first: char| first.is_ascii_alphanumeric())
        && text.chars().all(is_part)
        && !text.contains("..")
}

/// Behind `#` is the checksum of an archive, which looks random and is no secret.
fn has_secret(from: &str) -> bool {
    let (address, _) = from.split_once('#').unwrap_or((from, ""));
    let place = address.split_once("://").map_or("", |(_, rest)| rest);
    let host = place.split('/').next().unwrap_or_default();
    let who = host.rsplit_once('@').map(|(who, _)| who);

    // With SSH, everybody has the same name.
    who.is_some_and(|who| who != "git") || is_suspect(address)
}

/// The options for a plugin in a file, with its ID.
pub fn read(plugin: &Value) -> Result<(String, Vec<Field>), String> {
    let word = |name: &str| get(plugin, name).and_then(Value::as_text);

    let (Some(id), Some(source), Some(revision), Some(version), Some(can)) = (
        word("id"),
        word("source"),
        word("revision"),
        word("version"),
        get(plugin, "capabilities").and_then(texts),
    ) else {
        return Err(
            "Krabb needs the texts `id`, `source`, `revision`, and `version`, and the list `capabilities`"
                .to_owned(),
        );
    };

    // Without a slash, it would be one in the official index.
    let is_bare = !source.contains(['/', '\\', ':', '.']);
    let source = if is_bare { format!("./{source}") } else { source.to_owned() };

    // Both say that there is no commit.
    let revision = Some(revision).filter(|text| !text.is_empty()).unwrap_or(LOCAL);
    let is_said = revision != LOCAL || !source.starts_with(INDEX);

    let mut fields = vec![
        field("plugin", text(id)),
        field("plugin_version", text(version)),
        field("plugin_source", text(source)),
    ];

    fields.extend(is_said.then(|| field("plugin_revision", text(revision))));
    fields.push(field("plugin_capabilities", list(can)));

    Ok((id.to_owned(), fields))
}
