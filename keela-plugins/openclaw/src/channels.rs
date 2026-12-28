//! Who can write to OpenClaw, and where.
//!
//! The rules are from <https://docs.openclaw.ai/channels/groups> and the page of each platform. By itself, OpenClaw gives a stranger
//! a code, and whoever has the terminal can let them in with it. With an `allowlist`, only the people in the file get an answer, and not
//! those who were let in with a code before.

use keela_target::values::{block, entries, field, get, list, text, texts};
use keela_target::{Block, Field, Refused, Value};

use crate::variables;

/// Where the channels stand in the file.
pub const KEY: &str = "channels";

const ALLOWLIST: &str = "allowlist";
const DISABLED: &str = "disabled";
const OPEN: &str = "open";

pub const NOTHING: &str = "a setup has nothing for this part of a channel";

const ONLY_SOME: &str =
    "only some people or rooms there get an answer, and in a group of a setup everybody does";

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

/// The parts that can hold back people, or what they can do and see, although the others let them in. Without them, that
/// would be more than before.
const LESS: [&str; 6] =
    ["dm", "direct", "allowBots", "selfChatMode", "contextVisibility", "actions"];

/// What a channel has from here when it says nothing itself.
pub const DEFAULTS: &str = "defaults";

/// What a group of a setup has. With anything else, only some people or rooms in it could get an answer.
const OF_A_GROUP: [&str; 3] = ["requireMention", "groupPolicy", "enabled"];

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

impl Kind {
    /// Whether this is the ID of one person or of one group, and nothing that stands for others.
    fn is_id(self, id: &str, is_group: bool) -> bool {
        let is_number =
            |id: &str| !id.is_empty() && id.bytes().all(|letter| letter.is_ascii_digit());

        match (self, is_group) {
            (Self::Telegram, true) => is_number(id.strip_prefix('-').unwrap_or(id)),
            (Self::Telegram, false) | (Self::Discord, _) => is_number(id),

            // An older group has the number of a person and a time in its ID.
            (Self::Whatsapp, true) => {
                id.strip_suffix("@g.us").is_some_and(|id| id.split('-').all(is_number))
            }

            (Self::Whatsapp, false) => is_number(id.strip_prefix('+').unwrap_or(id)),
        }
    }
}

pub fn platforms() -> Vec<String> {
    PLATFORMS.iter().map(|platform| platform.name.to_owned()).collect()
}

/// The platform of a channel, and its whole entry in the file.
///
/// It is one entry and not one for each part, so that nothing else beside it can let more people in.
pub fn write(channel: &Block) -> Result<(&'static str, Value), Refused> {
    let name = &channel.name;
    let word = channel.field("platform").and_then(|field| field.value.as_text());

    let platform =
        PLATFORMS.iter().find(|platform| Some(platform.name) == word).ok_or_else(|| {
            Refused::field(
                "platform",
                format!("the channel `{name}` has a platform that OpenClaw does not know"),
            )
        })?;

    let people: Vec<_> = channel.words("people").map(str::to_owned).collect();
    let groups: Vec<_> = channel.words("groups").map(str::to_owned).collect();

    let odd_person = people.iter().find(|id| !platform.kind.is_id(id, false));
    let odd_group = groups.iter().find(|id| !platform.kind.is_id(id, true));

    let odd_person = odd_person.map(|id| ("people", id));
    let odd_group = odd_group.map(|id| ("groups", id));

    if let Some((field, id)) = odd_person.or(odd_group) {
        return Err(Refused::field(
            field,
            format!(
                "the channel `{name}` has {id:?}, which is no ID of one person or group on {}. The page about OpenClaw says how they \
                 look",
                platform.name
            ),
        ));
    }

    let mut value = vec![("enabled".to_owned(), Value::Bool(true))];
    let mut add = |key: &str, one: Value| value.push((key.to_owned(), one));

    match (channel.field("token"), platform.token) {
        (Some(token), Some(key)) => add(key, token.value.clone()),
        // OpenClaw also takes one from the environment that it runs in.
        (None, _) => {}

        (Some(_), None) => {
            return Err(Refused::field(
                "token",
                format!(
                    "the channel `{name}` has a token, and there is none on {}. Take it out, and sign in there with \
                     OpenClaw once",
                    platform.name
                ),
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

/// Where the people stand who can give it a command, such as `/new`: <https://docs.openclaw.ai/tools/slash-commands>.
///
/// Without it, somebody whom `commands` names could do that on Telegram, also when the channel does not let them in. With
/// it, only those in this list can.
pub fn commanders(platform: &str) -> [&str; 3] {
    ["commands", "allowFrom", platform]
}

/// The channels as they count, with what each of them has from the defaults.
pub fn effective(settings: &Value) -> Value {
    let all = get(settings, KEY).map(entries).unwrap_or_default();
    let defaults = get(settings, KEY).and_then(|all| get(all, DEFAULTS));
    let defaults = defaults.map(entries).unwrap_or_default();

    let named = all.iter().filter(|(name, _)| name != DEFAULTS);

    let whole = named.map(|(name, channel)| {
        let Value::Map(own) = channel else { return (name.clone(), channel.clone()) };

        let more = defaults.iter().filter(|(key, _)| {
            ["groupPolicy", "contextVisibility"].contains(&key.as_str())
                && get(channel, key).is_none()
        });

        (name.clone(), Value::Map(own.iter().chain(more).cloned().collect()))
    });

    Value::Map(whole.collect())
}

/// Whether somebody who can write to it cannot give it a command. In a setup, each of them can.
pub fn holds_back(settings: &Value, name: &str, channel: &Block) -> bool {
    let allowed = get(settings, "commands").and_then(|commands| get(commands, "allowFrom"));
    let allowed = allowed.and_then(|all| get(all, name).or_else(|| get(all, "*")));

    allowed.is_some_and(|allowed| {
        let allowed = texts(allowed).unwrap_or_default();

        // OpenClaw also takes these with a word in front.
        let bare = |id: &str| {
            let id = id.strip_prefix(name).and_then(|id| id.strip_prefix(':')).unwrap_or(id);

            id.strip_prefix("user:").unwrap_or(id).to_owned()
        };

        let allowed: Vec<_> = allowed.iter().map(|id| bare(id)).collect();

        !allowed.iter().any(|id| id == "*")
            && !channel.words("people").all(|person| allowed.iter().any(|id| id == person))
    })
}

/// Everybody who can give a command in the settings and beside the channel, as the keys and nothing more.
///
/// The list that Keela writes says nothing new.
pub fn others_who_command(settings: &Value) -> Vec<String> {
    let allowed = |platform: &str| {
        let channel = get(get(settings, KEY)?, platform)?;

        Some(get(channel, "allowFrom").and_then(texts).unwrap_or_default())
    };

    let mut found = Vec::new();

    for (key, value) in get(settings, "commands").map(entries).unwrap_or_default() {
        match (key.as_str(), value) {
            ("allowFrom", Value::Map(all)) => {
                let others = all
                    .iter()
                    .filter(|(name, ids)| texts(ids).is_none() || texts(ids) != allowed(name));

                found.extend(others.map(|(name, _)| format!("commands.allowFrom.{name}")));
            }

            _ => found.push(format!("commands.{key}")),
        }
    }

    found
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

    if let Some(key) = LESS.iter().find(|key| get(channel, key).is_some()) {
        return Err(format!(
            "its `{key}` can hold back people, or what they can do, and a setup has nothing for it"
        ));
    }

    let word = |key: &str| get(channel, key).and_then(Value::as_text);

    let plain = |id: String, is_group: bool| match variables::read(&id)? {
        Value::Text(id) if platform.kind.is_id(&id, is_group) => Ok(id),

        _ => Err(format!(
            "it has {id:?}, which does not say who that is, and a setup names everybody by an ID"
        )),
    };

    let ids = |key: &str| {
        let all = match get(channel, key) {
            Some(all) => texts(all).ok_or_else(|| format!("its `{key}` is no list of texts"))?,
            None => Vec::new(),
        };

        all.into_iter().map(|id| plain(id, false)).collect::<Result<Vec<_>, String>>()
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

    // The names of the entries are never replaced by a variable.
    if let Some(id) = groups.iter().find(|id| !platform.kind.is_id(id, true)) {
        return Err(format!("it has the group {id:?}, which is no ID that a setup can have"));
    }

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

    let some = get(channel, "groupAllowFrom").and_then(texts).unwrap_or_default();

    if policy != DISABLED && !some.is_empty() {
        left.push(("groupAllowFrom".to_owned(), ONLY_SOME.to_owned()));
    }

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

            // Everybody can, unless something in it says who.
            Kind::Discord => true,
            Kind::Whatsapp => policy == OPEN,
        };

        let place = format!("{}.{id}", platform.groups);

        if !is_open || get(rules, "enabled") == Some(&Value::Bool(false)) {
            left.push((place, ONLY_SOME.to_owned()));
            continue;
        }

        let more = entries(rules).iter().find(|(key, _)| !OF_A_GROUP.contains(&key.as_str()));

        if let Some((key, _)) = more {
            left.push((
                place,
                format!(
                    "its `{key}` can say that only some people or rooms there get an answer, or what they can do, and in a group \
                     of a setup everybody gets one"
                ),
            ));

            continue;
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
