//! Who can write to OpenClaw, and where.
//!
//! The rules are from <https://docs.openclaw.ai/channels/groups> and the page of each platform. By itself, OpenClaw gives a stranger
//! a code, and whoever has the terminal can let them in with it. With an `allowlist`, only the people in the file get an answer, and not
//! those who were let in with a code before.

use keela_target::values::{block, entries, field, get, list, text, texts};
use keela_target::{Block, Field, Value};

use crate::variables;

/// Where the channels stand in the file.
pub const KEY: &str = "channels";

const ALLOWLIST: &str = "allowlist";
const DISABLED: &str = "disabled";
const OPEN: &str = "open";

pub const NOTHING: &str = "a setup has nothing for this part of a channel";

/// The parts that a channel is read from.
const KNOWN: [&str; 9] = [
    "enabled",
    "configWrites",
    "dmPolicy",
    "allowFrom",
    "groupPolicy",
    "groupAllowFrom",
    "groups",
    "guilds",
    // Several bots on one platform, each with rules of its own.
    "accounts",
];

/// One that OpenClaw has a channel for.
struct Platform {
    name: &'static str,
    /// Where the token goes, when a bot has one there.
    token: Option<&'static str>,
    groups: &'static str,
    kind: Kind,
}

/// How everybody in a group can write to it, and nobody in another group.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Each group says so for itself: <https://docs.openclaw.ai/channels/telegram/access-control>.
    Telegram,
    /// A server without a list of people lets all of them: <https://docs.openclaw.ai/channels/discord/access-control>.
    Discord,
    /// Everybody can, and the list of groups holds the others back: <https://docs.openclaw.ai/channels/whatsapp>.
    Whatsapp,
}

/// Slack is not one of them, because a bot there needs two tokens, and a channel of a setup has one. Signal needs the phone
/// number of the bot, which a channel of a setup has no field for.
const PLATFORMS: [Platform; 3] = [
    Platform { name: "telegram", token: Some("botToken"), groups: "groups", kind: Kind::Telegram },
    Platform { name: "discord", token: Some("token"), groups: "guilds", kind: Kind::Discord },
    Platform { name: "whatsapp", token: None, groups: "groups", kind: Kind::Whatsapp },
];

pub fn platforms() -> Vec<String> {
    PLATFORMS.iter().map(|platform| platform.name.to_owned()).collect()
}

/// The platform of a channel, and its whole entry in the file.
///
/// It is one entry and not one for each part, so that nothing else beside it can let more people in.
pub fn write(channel: &Block) -> Result<(&'static str, Value), String> {
    let name = &channel.name;
    let word = channel.field("platform").and_then(|field| field.value.as_text());

    let platform =
        PLATFORMS.iter().find(|platform| Some(platform.name) == word).ok_or_else(|| {
            format!("the channel `{name}` has a platform that OpenClaw does not know")
        })?;

    let people: Vec<_> = channel.words("people").map(str::to_owned).collect();
    let groups: Vec<_> = channel.words("groups").map(str::to_owned).collect();

    if let Some(id) = people.iter().chain(&groups).find(|id| is_group_of_people(id)) {
        return Err(format!(
            "the channel `{name}` has {id:?}, which stands for everybody in a list that is somewhere else. Write each ID by \
             itself"
        ));
    }

    let mut value = vec![("enabled".to_owned(), Value::Bool(true))];
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    match (channel.field("token"), platform.token) {
        (Some(token), Some(key)) => add(key, token.value.clone()),
        // OpenClaw also takes one from the environment that it runs in.
        (None, _) => {}

        (Some(_), None) => {
            return Err(format!(
                "the channel `{name}` has a token, and there is none on {}. Take it out, and sign in there with \
                 OpenClaw once",
                platform.name
            ));
        }
    }

    // Otherwise a message could change who gets an answer.
    add("configWrites", Value::Bool(false));

    if people.is_empty() {
        add("dmPolicy", text(DISABLED));
    } else {
        add("dmPolicy", text(ALLOWLIST));
        add("allowFrom", list(people));
    }

    if groups.is_empty() {
        add("groupPolicy", text(DISABLED));

        return Ok((platform.name, Value::Map(value)));
    }

    add("groupPolicy", text(if platform.kind == Kind::Whatsapp { OPEN } else { ALLOWLIST }));

    let has_to_mention =
        !matches!(channel.field("mention").map(|field| &field.value), Some(Value::Bool(false)));

    let group = |id: String| {
        let mut rules = vec![("requireMention".to_owned(), Value::Bool(has_to_mention))];

        if platform.kind == Kind::Telegram {
            rules.push(("groupPolicy".to_owned(), text(OPEN)));
        }

        (id, Value::Map(rules))
    };

    add(platform.groups, Value::Map(groups.into_iter().map(group).collect()));

    Ok((platform.name, Value::Map(value)))
}

/// A name for a list of people that the settings have elsewhere, or for everybody who sees a room.
fn is_group_of_people(id: &str) -> bool {
    let id = id.to_ascii_lowercase();

    id == "*" || id.contains("accessgroup:")
}

/// Reads one channel. What it has beside a block goes to `left`, as its key and the reason.
///
/// # Errors
///
/// Says why no setup can have it. That is so for everything that lets in more people than a setup would say.
pub fn read(
    name: &str,
    channel: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let platform = PLATFORMS
        .iter()
        .find(|platform| platform.name == name)
        .ok_or("a setup has nothing for this platform")?;

    if get(channel, "enabled") == Some(&Value::Bool(false)) {
        return Err("it is off, and a setup only has channels that are on".to_owned());
    }

    if !get(channel, "accounts").map(entries).unwrap_or_default().is_empty() {
        return Err("it has several accounts, and a channel of a setup is one".to_owned());
    }

    let word = |key: &str| get(channel, key).and_then(Value::as_text);

    let plain = |id: String| match variables::read(&id)? {
        Value::Text(id) if !is_group_of_people(&id) => Ok(id),

        _ => Err(format!(
            "it has {id:?}, which does not say who that is, and a setup names everybody by an ID"
        )),
    };

    let ids = |key: &str| {
        let all = match get(channel, key) {
            Some(all) => texts(all).ok_or_else(|| format!("its `{key}` is no list of texts"))?,
            None => Vec::new(),
        };

        all.into_iter().map(plain).collect::<Result<Vec<_>, String>>()
    };

    let people = match word("dmPolicy") {
        Some(ALLOWLIST) => ids("allowFrom")?,
        Some(DISABLED) => Vec::new(),

        Some(OPEN) => {
            return Err("everybody can write to it, and a setup names each one".to_owned());
        }

        _ => {
            return Err(
                "it gives strangers a code to get in, and a setup names everybody who can write to it. Set its \
                 `dmPolicy` to `allowlist`, and export again"
                    .to_owned(),
            );
        }
    };

    let (groups, mention) = groups(platform, channel, left)?;

    let mut fields = vec![field("platform", text(name))];

    if let Some(key) = platform.token {
        match get(channel, key) {
            Some(Value::Text(token)) => fields.push(field("token", variables::read(token)?)),
            Some(_) => left.push((
                key.to_owned(),
                "it says where the token is kept, and a setup only has the name of a secret".to_owned(),
            )),
            None => left.push((
                key.to_owned(),
                "it is not in the file, so OpenClaw has it from somewhere else. The channel needs it there, too".to_owned(),
            )),
        }
    }

    fields.extend((!people.is_empty()).then(|| field("people", list(people))));

    fields.extend((!groups.is_empty()).then(|| field("groups", list(groups))));
    fields.extend(mention);

    for (key, _) in entries(channel) {
        let is_read = KNOWN.contains(&key.as_str()) || platform.token == Some(key);

        if !is_read {
            left.push((key.clone(), NOTHING.to_owned()));
        }
    }

    Ok(block("channel", name, fields))
}

/// The groups where everybody can write to it, and whether they have to name it.
///
/// One that only some people can use is left out, because in a setup everybody in it could.
fn groups(
    platform: &Platform,
    channel: &Value,
    left: &mut Vec<(String, String)>,
) -> Result<(Vec<String>, Option<Field>), String> {
    let word = |of: &Value, key: &str| get(of, key).and_then(Value::as_text).map(str::to_owned);

    let policy = word(channel, "groupPolicy").unwrap_or_else(|| ALLOWLIST.to_owned());
    let all = get(channel, platform.groups).map(entries).unwrap_or_default();

    if policy == DISABLED || all.is_empty() && policy == ALLOWLIST {
        return Ok((Vec::new(), None));
    }

    let is_everywhere = policy == OPEN && (all.is_empty() || platform.kind != Kind::Whatsapp);

    if is_everywhere || all.iter().any(|(id, _)| id == "*") {
        return Err("it answers in every group, and a setup names each one".to_owned());
    }

    let mut found = Vec::new();
    let mut quiet = Vec::new();

    for (id, rules) in all {
        let is_open = match platform.kind {
            Kind::Telegram => word(rules, "groupPolicy").as_deref() == Some(OPEN),

            Kind::Discord => {
                ["users", "roles", "channels"].iter().all(|key| get(rules, key).is_none())
            }

            Kind::Whatsapp => policy == OPEN,
        };

        let place = format!("{}.{id}", platform.groups);

        if !is_open || get(rules, "enabled") == Some(&Value::Bool(false)) {
            left.push((
                place,
                "only some people or rooms there get an answer, and in a group of a setup everybody does".to_owned(),
            ));

            continue;
        }

        for (key, _) in entries(rules) {
            if !["requireMention", "groupPolicy", "enabled"].contains(&key.as_str()) {
                left.push((format!("{place}.{key}"), NOTHING.to_owned()));
            }
        }

        quiet.push(get(rules, "requireMention") != Some(&Value::Bool(false)));
        found.push(id.clone());
    }

    let has_both = quiet.contains(&true) && quiet.contains(&false);

    if has_both {
        left.push((
            format!("{}.requireMention", platform.groups),
            "not every group has the same, and a channel of a setup has one for all. In this one, somebody has to name it"
                .to_owned(),
        ));
    }

    let mention = (!found.is_empty())
        .then(|| field("mention", Value::Bool(has_both || quiet.contains(&true))));

    Ok((found, mention))
}
