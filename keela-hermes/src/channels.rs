//! Who can write to Hermes, and where.
//!
//! The rules are from <https://hermes-agent.nousresearch.com/docs/user-guide/security> and the page of each platform, and what
//! decides between them is from `gateway/authz_mixin.py`. They stand in `.env`, because a variable there wins over the
//! settings. One without a value counts as if it was not there, so a list of nobody needs a word that is no ID.

use keela_target::values::{block, field, list, text};
use keela_target::{Block, Field, Value};

/// What stands for no room and no role.
const NOWHERE: &str = "none";

/// What a stranger gets for a message. By itself, Hermes gives them a code, and whoever has the terminal can let them in
/// with it.
const STRANGERS: &str = "unauthorized_dm_behavior";
const SILENCE: &str = "ignore";

const CODES: &str =
    "it gives strangers a code to get in, and a setup names everybody who can write to it";

/// One that Hermes has a channel for.
struct Platform {
    name: &'static str,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// <https://hermes-agent.nousresearch.com/docs/user-guide/messaging/telegram>
    Telegram,
    /// <https://hermes-agent.nousresearch.com/docs/user-guide/messaging/discord>
    Discord,
    /// <https://hermes-agent.nousresearch.com/docs/user-guide/messaging/whatsapp>
    Whatsapp,
}

/// Slack is not one of them, because a bot there needs two tokens, and a channel of a setup has one. Signal needs a server
/// and the phone number of the bot, which a channel of a setup has no field for.
const PLATFORMS: [Platform; 3] = [
    Platform { name: "telegram", kind: Kind::Telegram },
    Platform { name: "discord", kind: Kind::Discord },
    Platform { name: "whatsapp", kind: Kind::Whatsapp },
];

impl Kind {
    fn token(self) -> Option<&'static str> {
        match self {
            Self::Telegram => Some("TELEGRAM_BOT_TOKEN"),
            Self::Discord => Some("DISCORD_BOT_TOKEN"),
            Self::Whatsapp => None,
        }
    }

    fn people(self) -> &'static str {
        match self {
            Self::Telegram => "TELEGRAM_ALLOWED_USERS",
            Self::Discord => "DISCORD_ALLOWED_USERS",
            Self::Whatsapp => "WHATSAPP_ALLOWED_USERS",
        }
    }

    fn everybody(self) -> &'static str {
        match self {
            Self::Telegram => "TELEGRAM_ALLOW_ALL_USERS",
            Self::Discord => "DISCORD_ALLOW_ALL_USERS",
            Self::Whatsapp => "WHATSAPP_ALLOW_ALL_USERS",
        }
    }

    /// What has to be there beside the people, so that nothing else lets more of them in.
    fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            // The guest mode goes around the list of groups.
            Self::Telegram => &[("TELEGRAM_GUEST_MODE", "false"), ("TELEGRAM_ALLOW_BOTS", NOWHERE)],

            // Without the last one, a named person gets an answer in each room, where others read it.
            Self::Discord => &[
                ("DISCORD_ALLOWED_ROLES", NOWHERE),
                ("DISCORD_ALLOW_BOTS", NOWHERE),
                ("DISCORD_ALLOWED_CHANNELS", NOWHERE),
            ],

            Self::Whatsapp => &[
                ("WHATSAPP_ENABLED", "true"),
                ("WHATSAPP_MODE", "bot"),
                ("WHATSAPP_DM_POLICY", "allowlist"),
                ("WHATSAPP_GROUP_POLICY", "disabled"),
            ],
        }
    }

    /// Whether this is the ID of one person or of one group, and nothing that stands for others.
    fn is_id(self, id: &str, is_group: bool) -> bool {
        let is_number =
            |id: &str| !id.is_empty() && id.bytes().all(|letter| letter.is_ascii_digit());

        match (self, is_group) {
            (Self::Telegram, true) => id.strip_prefix('-').is_some_and(is_number),
            (Self::Whatsapp, false) => is_number(id.strip_prefix('+').unwrap_or(id)),
            _ => is_number(id),
        }
    }
}

/// The groups that anybody in them can write from, and the only ones where it answers at all.
const GROUPS: [&str; 2] = ["TELEGRAM_GROUP_ALLOWED_CHATS", "TELEGRAM_ALLOWED_CHATS"];
const MENTION: &str = "TELEGRAM_REQUIRE_MENTION";
/// People who can write to it only from a group.
const GROUP_PEOPLE: &str = "TELEGRAM_GROUP_ALLOWED_USERS";

pub fn platforms() -> Vec<String> {
    PLATFORMS.iter().map(|platform| platform.name.to_owned()).collect()
}

pub fn is_platform(key: &str) -> bool {
    PLATFORMS.iter().any(|platform| platform.name == key)
}

/// Whether a setting of `config.yaml` is written with a channel.
pub fn reads(key: &str) -> bool {
    key.split_once('.').is_some_and(|(platform, key)| is_platform(platform) && key == STRANGERS)
}

fn platform_of(channel: &Block) -> Result<&'static Platform, String> {
    let word = channel.field("platform").and_then(|field| field.value.as_text());

    PLATFORMS.iter().find(|platform| Some(platform.name) == word).ok_or_else(|| {
        format!("the channel `{}` has a platform that Hermes does not know", channel.name)
    })
}

/// A channel as it stands in the files.
#[derive(Debug, PartialEq)]
pub struct Written {
    pub platform: &'static str,
    /// For `.env`.
    pub variables: Vec<(&'static str, Value)>,
    /// For `config.yaml`.
    pub setting: (Vec<String>, Value),
}

pub fn write(channel: &Block) -> Result<Written, String> {
    let name = &channel.name;

    let Platform { name: platform, kind } = platform_of(channel)?;

    let people: Vec<_> = channel.words("people").collect();
    let groups: Vec<_> = channel.words("groups").collect();

    if *kind != Kind::Telegram && !groups.is_empty() {
        return Err(format!(
            "the channel `{name}` has groups on {platform}. As soon as Hermes has a list of people there, only those get an answer \
             in a group, and not everybody in it. Take `groups` out"
        ));
    }

    let odd_person = people.iter().find(|id| !kind.is_id(id, false));
    let odd_group = groups.iter().find(|id| !kind.is_id(id, true));

    if let Some(id) = odd_person.or(odd_group) {
        return Err(format!(
            "the channel `{name}` has {id:?}, which is no ID of one person or group on {platform}. The page about Hermes says how \
             they look"
        ));
    }

    // Without one, a setting for all platforms decides, which can let in everybody.
    if people.is_empty() {
        return Err(format!(
            "the channel `{name}` names nobody in `people`, and Hermes needs at least one to keep the others out"
        ));
    }

    let mut variables = Vec::new();
    let mut add = |name, value: &str| variables.push((name, text(value)));

    // It takes the numbers without the sign.
    let people: Vec<_> = people.iter().map(|id| id.trim_start_matches('+')).collect();

    add(kind.people(), &people.join(","));
    add(kind.everybody(), "false");

    for (name, value) in kind.rules() {
        add(name, value);
    }

    if *kind == Kind::Telegram {
        let groups = if groups.is_empty() { NOWHERE.to_owned() } else { groups.join(",") };

        for name in GROUPS {
            add(name, &groups);
        }

        let has_to_mention =
            !matches!(channel.field("mention").map(|field| &field.value), Some(Value::Bool(false)));

        let word = if has_to_mention { "true" } else { "false" };

        add(MENTION, word);
    }

    match (channel.field("token"), kind.token()) {
        (Some(token), Some(name)) => variables.push((name, token.value.clone())),
        // Hermes also takes one from the environment that it runs in.
        (None, _) => {}

        (Some(_), None) => {
            return Err(format!(
                "the channel `{name}` has a token, and there is none on {platform}. Take it out, and sign in there with \
                 `hermes whatsapp`"
            ));
        }
    }

    let setting = (vec![(*platform).to_owned(), STRANGERS.to_owned()], text(SILENCE));

    Ok(Written { platform, variables, setting })
}

/// Who gets the answer of a schedule, as Hermes needs it:
/// <https://hermes-agent.nousresearch.com/docs/user-guide/features/cron#delivery-options>.
pub fn receiver(schedule: &Block) -> Result<Option<String>, String> {
    let to = schedule.field("to").and_then(|field| field.value.as_text());

    let (Some(channel), Some(to)) = (schedule.listed("channels").next(), to) else {
        return Ok(None);
    };

    // One that is in no setup was not looked at yet.
    let Written { platform, .. } = write(channel)?;

    if platform_of(channel)?.kind == Kind::Telegram {
        Ok(Some(format!("{platform}:{to}")))
    } else {
        Err(format!(
            "the schedule `{}` answers on {platform}, and Hermes only has a way to name one person or group on Telegram. Take \
             `channels` and `to` out. The answer is in `.hermes/cron/output/` then",
            schedule.name
        ))
    }
}

/// The channel that a schedule answers in, and to whom.
pub fn receiver_of<'c>(deliver: &'c str, channels: &'c [Block]) -> Option<(&'c Block, &'c str)> {
    let (platform, to) = deliver.split_once(':')?;

    let channel = channels.iter().find(|channel| {
        platform_of(channel)
            .is_ok_and(|found| found.name == platform && found.kind == Kind::Telegram)
    })?;

    let is_named = channel.words("people").chain(channel.words("groups")).any(|id| id == to);

    is_named.then_some((channel, to))
}

/// Whether a variable has the token of a channel or one of its rules.
pub fn is_known(name: &str) -> bool {
    is_rule(name) || PLATFORMS.iter().any(|platform| platform.kind.token() == Some(name))
}

/// Whether a variable says who can write to Hermes, or where.
pub fn is_rule(name: &str) -> bool {
    PLATFORMS.iter().any(|Platform { kind, .. }| {
        kind.people() == name
            || kind.everybody() == name
            || kind.rules().iter().any(|(rule, _)| *rule == name)
    }) || GROUPS.contains(&name)
        || [MENTION, GROUP_PEOPLE].contains(&name)
}

/// Reads all channels from the variables: each with its name, and why no setup can have it otherwise.
///
/// That is so for everything that lets in more people than a setup would say.
pub fn read<'v>(
    value_of: &impl Fn(&str) -> Option<&'v str>,
    left: &mut Vec<(String, String)>,
) -> Vec<(&'static str, Result<Block, String>)> {
    let is_there = |platform: &&Platform| match platform.kind.token() {
        Some(token) => value_of(token).is_some(),
        None => value_of("WHATSAPP_ENABLED").is_some_and(is_on),
    };

    let channels = PLATFORMS
        .iter()
        .filter(is_there)
        .map(|platform| (platform.name, one(platform, value_of, left)));

    channels.collect()
}

fn is_on(word: &str) -> bool {
    ["true", "1", "yes", "on"].contains(&word.trim().to_ascii_lowercase().as_str())
}

fn one<'v>(
    platform: &Platform,
    value_of: &impl Fn(&str) -> Option<&'v str>,
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let Platform { name, kind } = platform;

    if value_of(kind.everybody()).is_some_and(is_on) {
        return Err("everybody can write to it, and a setup names each one".to_owned());
    }

    let ids = |variable: &str, is_group: bool| {
        let all = value_of(variable).unwrap_or_default().split(',').map(str::trim);
        let all = all.filter(|id| !id.is_empty() && *id != NOWHERE);

        let id = |id: &str| {
            if kind.is_id(id, is_group) {
                Ok(id.to_owned())
            } else {
                Err(format!(
                    "`{variable}` has {id:?}, which does not say who that is, and a setup names everybody by an ID"
                ))
            }
        };

        all.map(id).collect::<Result<Vec<_>, _>>()
    };

    let people = ids(kind.people(), false)?;

    if people.is_empty() {
        return Err(format!("{CODES}. Put them into `{}`, and export again", kind.people()));
    }

    let mut fields = vec![field("platform", text(*name))];

    if let Some(token) = kind.token() {
        let secret = keela_target::Part::Secret(token.to_owned());

        fields.push(field("token", Value::Secret(vec![secret])));
    }

    fields.push(field("people", list(people)));

    if *kind == Kind::Telegram {
        let gate = value_of(GROUPS[1]).map(|_| ids(GROUPS[1], true)).transpose()?;
        let mut all = ids(GROUPS[0], true)?;

        // It answers in none that is not on both lists, and without the second one, in every group with somebody of `people`.
        match gate {
            Some(gate) => all.retain(|id| gate.contains(id)),

            None => left.push((
                GROUPS[1].to_owned(),
                "without it, `people` get an answer in every group, and in a setup only in `groups`"
                    .to_owned(),
            )),
        }

        fields.extend(groups(&all, value_of(MENTION).is_some_and(is_on)));

        if value_of(GROUP_PEOPLE).is_some() {
            left.push((
                GROUP_PEOPLE.to_owned(),
                "only some people in a group get an answer, and in a group of a setup everybody does"
                    .to_owned(),
            ));
        }
    }

    for (variable, usual) in kind.rules() {
        let is_other = |value: &str| {
            value != *usual && !(["false", NOWHERE].contains(usual) && !is_a_rule(value))
        };

        if value_of(variable).is_some_and(is_other) {
            left.push(((*variable).to_owned(), format!("in a setup, it is always `{usual}`")));
        }
    }

    Ok(block("channel", name, fields))
}

/// Whether a value lets somebody in, or answers somewhere.
fn is_a_rule(value: &str) -> bool {
    !["", "false", "0", "no", "off", NOWHERE].contains(&value.trim().to_ascii_lowercase().as_str())
}

fn groups(groups: &[String], has_to_mention: bool) -> Vec<Field> {
    if groups.is_empty() {
        return Vec::new();
    }

    vec![
        field("groups", list(groups.iter().cloned())),
        field("mention", Value::Bool(has_to_mention)),
    ]
}
