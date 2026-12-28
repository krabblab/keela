//! What Krabb has beside the options, and why a setup has nothing for it.
//!
//! See <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/configuration.md>.

use keela_target::Value;
use keela_target::values::entries;

pub const NOTHING: &str = "a setup has nothing for this setting";

const NEWER: &str = "it is from a Krabb after 0.1.4, and a setup has nothing for it yet";

const NAMED: &str = "it has another name in the next Krabb, so a setup has neither. Set it with `krabb config set` after the import";

const GUESTS: &str = "it says what strangers can do where a channel names nobody, and with a setup they only chat. \
                      Name the people there instead";

const CLIENT: &str = "Krabb does nothing with it, because whoever sits at a client is its owner";

/// Settings that matter, or that say more than that nobody knows them. The names are those in a file, without
/// the channel or the client.
const REASONS: [(&str, &str); 20] = [
    (
        "rules",
        "they let commands run without a question, and an import takes them away. Save them again with \
         `krabb approval allow`",
    ),
    (
        "visibility",
        "it shows the conversations of one place in others, and a setup has nothing for it",
    ),
    ("roles.guest", GUESTS),
    (
        "plugins",
        "it says which plugin does what, such as who keeps the memory. Choose again with `krabb plugin use`",
    ),
    ("shares", "it lets plugins share secrets, and it has another name in the next Krabb"),
    ("secrets", "it lets plugins share secrets, and a setup has nothing for it"),
    ("hatch", "it says who can change the personality, and it has another name in the next Krabb"),
    ("personality", "it says who can change the personality, and a setup has nothing for it"),
    ("update", NAMED),
    ("updates", NAMED),
    ("scheduler", NAMED),
    ("tools", "Krabb does nothing with it here. Say it for each channel or client"),
    ("shell", "it only counts for clients, and only without a preset. Say it for each client"),
    ("roles.admin", CLIENT),
    ("roles.member", CLIENT),
    ("progress", NEWER),
    ("timezone", NEWER),
    ("schedules", NEWER),
    ("concurrency", "it says how much works at once, and a setup has nothing for it"),
    ("backups", "it says how many backups Krabb keeps, and a setup has nothing for it"),
];

/// What a channel or a client can lose without doing more than before.
const HARMLESS: [&str; 4] = ["updates", "progress", "visibility", "roles.guest"];

pub fn reason(key: &str) -> &'static str {
    // The next Krabb uses the same word for something else, which is a table.
    if key.starts_with("updates.") {
        return NEWER;
    }

    REASONS.iter().find(|(name, _)| *name == key).map_or(NOTHING, |(_, why)| *why)
}

/// Whether a channel or a client without it is held back as much as before.
pub fn is_harmless(key: &str, is_client: bool) -> bool {
    HARMLESS.contains(&key) || is_client && matches!(key, "roles.admin" | "roles.member")
}

/// The settings that are not `known`, each with the names that lead to it. A table with something known in it is
/// looked through.
pub fn unknown(settings: &Value, known: &[&str]) -> Vec<String> {
    fn look(settings: &Value, around: &str, known: &[&str], found: &mut Vec<String>) {
        for (name, value) in entries(settings) {
            let key = format!("{around}{name}");
            let inside = format!("{key}.");
            let is_table = matches!(value, Value::Map(_));

            // Krabb writes an empty list for the places that nothing is shown in.
            let is_empty =
                key == "visibility" && matches!(value, Value::List(all) if all.is_empty());

            if known.contains(&key.as_str()) || is_empty {
                continue;
            }

            let is_known = key == "updates" || known.iter().any(|known| known.starts_with(&inside));

            if is_table && is_known {
                look(value, &inside, known, found);
            } else {
                found.push(key);
            }
        }
    }

    let mut found = Vec::new();

    look(settings, "", known, &mut found);
    found
}
