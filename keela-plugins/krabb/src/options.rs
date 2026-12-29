//! What only Krabb has, as options that go into one place each.
//!
//! The names here are those of Krabb, with the table in front where the name alone would say too little. See
//! <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/configuration.md>.

use keela_target::Value;
use keela_target::options::{Limit, Owner, Takes};
pub use keela_target::options::{Own, read, write};

use crate::describe::{NAME, TITLE};

const KRABB: Owner = Owner { name: NAME, title: TITLE };

/// The first one is the most careful, as everywhere here.
const PRESETS: Takes =
    Takes::Choice(&["restricted", "hardened", "standard", "loose", "unrestricted"]);

const LENIENT: &[&str] = &["loose", "unrestricted"];
const PEOPLE: &str = "whoever imports it would hand their Krabb to the people in it";
const NO_QUESTION: &str = "it would work there without a question to anybody";

/// The clients that come with Krabb. Every other one is an agent elsewhere, with a token.
pub const CLIENTS: [&str; 2] = ["tui", "cli"];

/// What a setup is for, when it is not for all of Krabb.
pub const PLACE: [Own; 2] = [
    own(
        "channel",
        "",
        Takes::Text,
        "The channel that the setup is for, such as telegram. Its model and options then count only there",
    ),
    own(
        "client",
        "",
        Takes::Choice(&CLIENTS),
        "The client that the setup is for. Its model and options then count only there",
    ),
];

/// Which Krabb a setup is for. It is no setting, and Keela alone reads it.
pub const FOLDER: [Own; 1] = [own(
    "home",
    "",
    Takes::Text,
    "The folder of another Krabb than your usual one, as KRABB_HOME has it. A whole path, or one that begins with ~/",
)];

/// Settings for all of Krabb, or for one channel or client.
pub const SHARED: [Own; 3] = [
    own("provider", "provider", Takes::Text, "The plugin that models come from, such as openai"),
    own(
        "approval",
        "approval",
        Takes::Choice(&["prompt", "off", "auto"]),
        "Whether it asks before it changes something. off takes the tools away. A project cannot choose auto",
    ).limit(Limit::Words(&["prompt", "off"]))
    .risky(&["auto"], NO_QUESTION),
    own(
        "preset",
        "preset",
        PRESETS,
        "What the owner can do, and the most for other roles. A project cannot choose loose or unrestricted",
    ).limit(Limit::Words(&["restricted", "hardened", "standard"]))
    .risky(LENIENT, NO_QUESTION),
];

/// What a channel or a client can use. For all of Krabb, a setup can only turn it off, and then it is off in every
/// place: Krabb itself does nothing with such a setting once there is a preset.
pub const POWERS: [Own; 2] = [
    own(
        "tools",
        "tools",
        Takes::Switch,
        "Whether it uses tools. on is only for a client, or a channel that names somebody",
    ).limit(Limit::Words(&["off"])),
    own(
        "shell",
        "shell",
        Takes::Switch,
        "Whether it runs commands. on is only for a client or a channel with names, and not for a project",
    ).limit(Limit::Words(&["off"]))
    .risky(&["on"], "commands would run there, on the computer of everybody who imports it"),
];

/// Refinements for each role: <https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/access.md>.
///
/// Guests have none. They are there only where a channel names nobody, and those get no tools.
macro_rules! role {
    ($role:literal, $who:literal) => {
        [
            own(
                concat!($role, "_preset"),
                concat!("roles.", $role, ".preset"),
                PRESETS,
                concat!("What ", $who, " can do. A project cannot choose loose or unrestricted"),
            )
            .limit(Limit::Words(&["restricted", "hardened", "standard"]))
            .risky(LENIENT, NO_QUESTION),
            own(
                concat!($role, "_visibility"),
                concat!("roles.", $role, ".visibility"),
                Takes::Choice(&["chat", "integration", "all"]),
                concat!("Which conversations ", $who, " can reach. A project can only choose chat"),
            )
            .limit(Limit::Words(&["chat"]))
            .risky(&["integration", "all"], "it shows the conversations of others there"),
            own(
                concat!($role, "_files"),
                concat!("roles.", $role, ".files"),
                Takes::Choice(&["folder", "workspace", "home", "system"]),
                concat!(
                    "Which files commands of ",
                    $who,
                    " reach. A project cannot choose home or system"
                ),
            )
            .limit(Limit::Words(&["folder", "workspace"]))
            .risky(&["home", "system"], "commands would read the files of a person there"),
            own(
                concat!($role, "_elevation"),
                concat!("roles.", $role, ".elevation"),
                Takes::Choice(&["none", "packages", "services", "full"]),
                concat!(
                    "Which commands of an administrator ",
                    $who,
                    " can run. A project can only choose none"
                ),
            )
            .limit(Limit::Words(&["none"]))
            .risky(
                &["packages", "services", "full"],
                "commands would run there as the administrator",
            ),
            own(
                concat!($role, "_search"),
                concat!("roles.", $role, ".search"),
                Takes::Bool,
                concat!("Whether the provider searches the web for ", $who),
            )
            .limit(Limit::Words(&["false"])),
        ]
    };
}

/// The only role that a client has.
pub const OWNER: [Own; 5] = role!("owner", "the owner");

const ADMIN: [Own; 5] = role!("admin", "an admin");
const MEMBER: [Own; 5] = role!("member", "a member");

pub const ROLES: [Own; 15] = {
    let [a, b, c, d, e] = OWNER;
    let [f, g, h, i, j] = ADMIN;
    let [k, l, m, n, o] = MEMBER;

    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o]
};

/// Settings that a channel and a client have, and all of Krabb does not.
pub const SECTION: [Own; 2] = [
    own("search", "search", Takes::Bool, "Whether the provider searches the web there")
        .limit(Limit::Words(&["false"])),
    own("worktree", "worktree", Takes::Bool, "Whether each conversation has a copy of the files")
        .limit(Limit::Words(&["true"])),
];

/// Who a channel listens to. All of these have to fit.
pub const CHANNEL: [Own; 7] = [
    own("allow", "allow", Takes::List, "The IDs of the groups that it answers in")
        .limit(Limit::NotEmpty),
    own("mention", "mention", Takes::Text, "The word that a message needs, such as @krabb")
        .limit(Limit::NotEmpty),
    own("owner", "owner", Takes::Text, "The ID of the owner there. Only with --home")
        .limit(Limit::NotEmpty)
        .only_home(PEOPLE),
    own("admin", "admin", Takes::List, "The IDs of admins there. Only with --home")
        .limit(Limit::NotEmpty)
        .only_home(PEOPLE),
    own("member", "member", Takes::List, "The IDs of members there. Only with --home")
        .limit(Limit::NotEmpty)
        .only_home(PEOPLE),
    own("topic", "topic", Takes::List, "The only topics that it answers in").limit(Limit::NotEmpty),
    own("thread", "thread", Takes::List, "The only threads that it answers in")
        .limit(Limit::NotEmpty),
];

pub const CLIENT: [Own; 1] = [own("theme", "theme", Takes::Bool, "Whether it has colors")];

/// Settings for all of Krabb, also where a setup is for a channel or a client.
pub const MAIN: [Own; 8] = [
    own("name", "name", Takes::Text, "What Krabb calls itself, with at most 64 letters"),
    own(
        "max_seconds",
        "inference.max_seconds",
        Takes::Int,
        "How many seconds a request can take, from 1 to 86400",
    ),
    own(
        "queue_seconds",
        "inference.queue_seconds",
        Takes::Int,
        "How many seconds a request waits for its provider, from 1 to 300",
    ),
    own("task_tokens", "inference.task_tokens", Takes::Int, "How many tokens a task can use"),
    own("day_tokens", "inference.day_tokens", Takes::Int, "How many tokens a day can use"),
    own(
        "task_seconds",
        "inference.task_seconds",
        Takes::Int,
        "How many seconds models can work on a task",
    ),
    own(
        "task_ceiling_seconds",
        "inference.task_ceiling_seconds",
        Takes::Int,
        "To how many seconds a person can raise task_seconds",
    ),
    own(
        "operation_seconds",
        "operations.max_seconds",
        Takes::Int,
        "How many seconds work outside of Krabb can take",
    ),
];

/// One plugin that the import installs. Its module writes them.
pub const PLUGIN: [Own; 5] = [
    own("plugin", "", Takes::Text, "The ID of a plugin that the import installs. A setup has one"),
    own("plugin_version", "", Takes::Text, "The exact version of the plugin"),
    own(
        "plugin_source",
        "",
        Takes::Text,
        "Where the plugin is from, such as index:telegram. A project can only choose the official index",
    ),
    own(
        "plugin_revision",
        "",
        Takes::Text,
        "The commit of a plugin that is not from the official index, or local for a folder",
    ),
    own(
        "plugin_capabilities",
        "",
        Takes::List,
        "Everything that the plugin says it can do, such as channel, exactly as it says it",
    ),
];

pub const AGENT: [Own; 1] = [own(
    "provider",
    "provider",
    Takes::Text,
    "The plugin that its model comes from, such as openai. Every agent needs one",
)];

const fn own(name: &'static str, key: &'static str, takes: Takes, note: &'static str) -> Own {
    Own::new(&KRABB, name, key, takes, note)
}

/// Whether Krabb takes it as the name of a plugin, a channel, or an agent.
pub fn is_id(id: &str) -> bool {
    let is_part = |letter: char| matches!(letter, 'a'..='z' | '0'..='9' | '-');

    !id.is_empty() && id.chars().all(is_part)
}

/// The most that is still a number for Krabb once it is in thousandths.
const MOST_SECONDS: i64 = (u64::MAX / 1_000).cast_signed();

/// What is wrong with a value, although it has the right type. Krabb would refuse the whole file.
pub fn mistake(name: &str, value: &Value) -> Option<String> {
    let wrong = match (name, value) {
        ("provider", Value::Text(id)) if !is_id(id) => {
            "is no ID of a plugin. Those have small letters, digits, and `-`"
        }

        ("name", Value::Text(name))
            if name.trim().is_empty() || name.len() > 64 || name.contains(char::is_control) =>
        {
            "needs 1 to 64 letters in one line"
        }

        ("model", Value::Text(model)) if model.trim().is_empty() || model.len() > 256 => {
            "needs 1 to 256 letters"
        }

        ("model", Value::Text(model)) if model.contains(char::is_control) => {
            "needs a name in one line, without a tab"
        }

        (_, Value::Int(..1)) => "has to be more than 0",
        ("max_seconds", Value::Int(86_401..)) => "is at most 86400",
        ("queue_seconds", Value::Int(301..)) => "is at most 300",

        ("task_tokens" | "day_tokens", _) => return None,

        // Krabb counts in thousandths of it.
        (_, Value::Int(number)) if *number > MOST_SECONDS => "is more seconds than Krabb can count",

        ("allow" | "admin" | "member" | "topic" | "thread", Value::List(ids))
            if ids.iter().any(is_blank) =>
        {
            "has an ID that is empty or has a space around it, and that is nobody's"
        }

        ("owner" | "mention", text) if is_blank(text) => {
            "is empty or has a space around it, and that is nobody's"
        }

        _ => return None,
    };

    Some(format!("`{name}` {wrong}"))
}

/// A sender without an ID is an empty one for Krabb.
fn is_blank(id: &Value) -> bool {
    id.as_text().is_none_or(|id| id.is_empty() || id.trim() != id)
}
