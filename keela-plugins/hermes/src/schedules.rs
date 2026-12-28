//! What Hermes begins by itself.
//!
//! It keeps a definition and what became of it in one record, and reads the file each minute:
//! <https://hermes-agent.nousresearch.com/docs/user-guide/features/cron>. Keela owns only the definition. A record without
//! `next_run_at` gets its next time from Hermes. One that has it keeps it until then, whatever its `expr` says by now
//! (`_evaluate_due_job` in `cron/jobs.py`), so another time makes another record.

use keela_target::values::{block, entries, field, get, text};
use keela_target::{Block, Refused, Value, is_name, json};
use serde_json::Value as Json;

use crate::channels;

const JOBS: &str = "jobs";

/// Before the name of a schedule in the ID of its job, so that Keela never changes one of somebody else.
const OWNER: &str = "keela-";

/// How many letters the mark of a time has at the end of an ID, after a `-`.
const MARK: usize = 8;

/// Where the answer goes when nobody gets it: into a file, which `hermes cron runs` names.
const LOCAL: &str = "local";

pub const NOTHING: &str = "a setup has nothing for this part of a job";

/// Parts that make something else of a job than an agent with a task.
const OTHER: [&str; 6] =
    ["script", "no_agent", "monitor_script", "monitor_url", "context_from", "workdir"];

/// Parts of a definition that a setup has nothing for, and that change what somebody gets: `cron/job_definition.py`.
const LOST: [&str; 13] = [
    "skills",
    "skill",
    "model",
    "provider",
    "base_url",
    "enabled_toolsets",
    "attach_to_session",
    "reasoning_effort",
    "failure_deliver",
    "grace_minutes",
    "jitter_seconds",
    "catch_up",
    "wrap_response",
];

/// The ID of the job for a schedule, with a mark of its time.
fn id_of(name: &str, cron: &str, zone: &str) -> String {
    format!("{OWNER}{name}-{:08x}", mark(&format!("{cron}\n{zone}")))
}

/// The hash FNV-1a. It has to be the same in each version of Keela, and keeps nothing secret.
fn mark(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// The name of the schedule that Keela made a job for.
fn schedule_of(id: &str) -> Option<&str> {
    let name = id.strip_prefix(OWNER)?;

    let is_mark = |end: &str| {
        end.len() == MARK && end.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };

    match name.rsplit_once('-') {
        Some((name, end)) if is_mark(end) => Some(name),
        _ => Some(name),
    }
}

/// The parts of a job, each with the names that lead to it.
pub fn write(schedule: &Block) -> Result<Vec<(Vec<String>, Value)>, Refused> {
    let Block { name, .. } = schedule;
    let word = |key: &str| schedule.field(key).and_then(|field| field.value.as_text());

    let cron = word("cron")
        .ok_or_else(|| Refused::field("cron", format!("the schedule `{name}` has no time")))?;

    let instructions = word("instructions").ok_or_else(|| {
        Refused::field("instructions", format!("the schedule `{name}` has no instructions"))
    })?;

    let when = [("kind", "cron"), ("expr", cron), ("display", cron)];
    let when = when.map(|(key, value)| (key.to_owned(), text(value))).to_vec();

    let deliver = channels::receiver(schedule)?.unwrap_or_else(|| LOCAL.to_owned());

    let mut parts = vec![
        ("name", text(name.as_str())),
        ("prompt", text(instructions)),
        ("schedule", Value::Map(when)),
        ("schedule_display", text(cron)),
        ("deliver", text(deliver)),
    ];

    parts.extend(word("timezone").map(|zone| ("timezone", text(zone))));

    let id = id_of(name, cron, word("timezone").unwrap_or_default());
    let key = |part: &str| vec![JOBS.to_owned(), format!("[id={id}]"), part.to_owned()];

    Ok(parts.into_iter().map(|(part, value)| (key(part), value)).collect())
}

/// Reads the file with the jobs. Hermes writes a `null` for all that a job does not have, so that is taken out first.
///
/// # Errors
///
/// Fails for what is no JSON object.
pub fn read_file(file: &str, target: &str, left: &mut Vec<String>) -> Result<Value, String> {
    let plain = serde_json::from_str(file).ok().map(without_nulls);
    let file = plain.map_or_else(|| file.to_owned(), |plain| plain.to_string());

    json::read(&file, target, left)
}

fn without_nulls(value: Json) -> Json {
    match value {
        Json::Array(items) => {
            items.into_iter().filter(|item| !item.is_null()).map(without_nulls).collect()
        }

        Json::Object(entries) => entries
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key, without_nulls(value)))
            .collect(),

        other => other,
    }
}

/// The jobs of a file, each with what it is called there.
pub fn all(file: &Value) -> impl Iterator<Item = (String, &Value)> {
    let jobs = match get(file, JOBS) {
        Some(Value::List(jobs)) => jobs.as_slice(),
        _ => &[],
    };

    jobs.iter().enumerate().map(|(index, job)| {
        let name = ["name", "id"].iter().find_map(|key| get(job, key)?.as_text());

        (name.map_or_else(|| format!("{}", index + 1), str::to_owned), job)
    })
}

/// Reads one job. What it has beside a block goes to `left`, as its key and the reason.
///
/// # Errors
///
/// Says why no setup can have it.
pub fn read(
    name: &str,
    job: &Value,
    channels: &[Block],
    left: &mut Vec<(String, String)>,
) -> Result<Block, String> {
    let word = |key: &str| get(job, key).and_then(Value::as_text).filter(|word| !word.is_empty());

    let is_off = get(job, "enabled") == Some(&Value::Bool(false));

    if is_off || matches!(word("state"), Some("paused" | "completed")) {
        return Err("it does not run any more, and a setup only has schedules that do".to_owned());
    }

    let is_set = |key: &str| match get(job, key) {
        None | Some(Value::Bool(false)) => false,
        Some(Value::Text(text)) => !text.is_empty(),
        Some(Value::List(items)) => !items.is_empty(),
        Some(_) => true,
    };

    if let Some(key) = OTHER.iter().find(|key| is_set(key)) {
        return Err(format!("its `{key}` makes something else of it than a task for the agent"));
    }

    let when = get(job, "schedule");
    let part = |key: &str| when.and_then(|when| get(when, key)).and_then(Value::as_text);

    let (Some("cron"), Some(cron)) = (part("kind"), part("expr")) else {
        return Err(
            "it runs once or after some time, and a setup only has times as in cron".to_owned()
        );
    };

    let prompt = word("prompt").ok_or("it says nothing to the agent")?;

    let mut fields = vec![field("cron", text(cron)), field("instructions", text(prompt))];

    fields.extend(word("timezone").map(|zone| field("timezone", text(zone))));

    match word("deliver").unwrap_or(LOCAL) {
        LOCAL => {}

        deliver => {
            let (channel, to) = channels::receiver_of(deliver, channels).ok_or_else(|| {
                format!("its answer goes to {deliver:?}, which is nobody whom a channel of the setup names")
            })?;

            fields.push(field("channels", Value::List(vec![Value::Block(channel.clone())])));
            fields.push(field("to", text(to)));
        }
    }

    let lost = entries(job).iter().filter(|(key, _)| LOST.contains(&key.as_str()) && is_set(key));

    left.extend(lost.map(|(key, _)| (key.clone(), NOTHING.to_owned())));

    let times = get(job, "repeat").and_then(|repeat| get(repeat, "times"));

    if times.is_some() {
        left.push((
            "repeat".to_owned(),
            "it only runs some times, and a schedule of a setup runs until you take it out"
                .to_owned(),
        ));
    }

    Ok(block("schedule", &name_of(job, name), fields))
}

/// The ID of a job that is not from Keela.
pub fn other_id(job: &Value) -> Option<&str> {
    let id = get(job, "id").and_then(Value::as_text)?;

    (is_name(id) && !id.starts_with(OWNER)).then_some(id)
}

/// A name that a setup can have. One of Keela comes back as it was.
fn name_of(job: &Value, name: &str) -> String {
    let id = get(job, "id").and_then(Value::as_text);

    if let Some(own) = id.and_then(schedule_of) {
        return own.to_owned();
    }

    let plain = |letter: char| match letter.to_ascii_lowercase() {
        letter if letter.is_ascii_alphanumeric() => letter,
        _ => '-',
    };

    let name: String = name.chars().map(plain).collect();
    let words: Vec<_> = name.split('-').filter(|word| !word.is_empty()).collect();

    words.join("-")
}
