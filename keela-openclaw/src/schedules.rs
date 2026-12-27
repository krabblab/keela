//! What OpenClaw begins by itself.
//!
//! It keeps its jobs in a database, and only its own command changes them, while its Gateway runs:
//! <https://docs.openclaw.ai/automation/cron-jobs/managing-jobs>. So what to do then stands in a file, and a person runs the command,
//! which only names that file. It can run again: a job with the same key is changed and not added once more.

use keela_target::values::text;
use keela_target::{Block, Command, Output, frontmatter};

use crate::places::SCHEDULES;

pub const PROGRAM: &str = "openclaw";

/// Before the name of a schedule in the key of its job, so that Keela never changes one of somebody else.
const OWNER: &str = "keela:";

/// What to do, with the time and the receiver at the top.
///
/// OpenClaw does not read those there. But with them, a change of either is a change of a file, so a person sees that the
/// command has to run again.
pub fn file(schedule: &Block) -> Result<Output, String> {
    let Block { name, .. } = schedule;
    let word = |key: &str| schedule.field(key).and_then(|field| field.value.as_text());

    let instructions =
        word("instructions").ok_or_else(|| format!("the schedule `{name}` has no instructions"))?;

    let fields = ["cron", "timezone"].map(|key| (key, word(key)));

    let fields = fields
        .into_iter()
        .chain([("channel", platform(schedule)), ("to", word("to"))])
        .filter_map(|(key, value)| Some((key.to_owned(), text(value?))));

    Ok(Output::File {
        path: format!("{SCHEDULES}{name}.md"),
        text: frontmatter::write(&fields.collect::<Vec<_>>(), instructions),
        is_executable: false,
    })
}

/// Where the answer goes.
fn platform(schedule: &Block) -> Option<&str> {
    let channel = schedule.listed("channels").next()?;

    channel.field("platform")?.value.as_text()
}

pub fn command(schedule: &Block) -> Result<Command, String> {
    let Block { name, .. } = schedule;
    let word = |key: &str| schedule.field(key).and_then(|field| field.value.as_text());

    let cron = word("cron").ok_or_else(|| format!("the schedule `{name}` has no time"))?;

    // One blank between two parts is all that a command for a person has.
    let cron = cron.split_whitespace().collect::<Vec<_>>().join(" ");

    let mut words = vec![
        PROGRAM.to_owned(),
        "automations".to_owned(),
        "add".to_owned(),
        "--declaration-key".to_owned(),
        format!("{OWNER}{name}"),
        "--name".to_owned(),
        name.clone(),
        "--cron".to_owned(),
        cron,
    ];

    if let Some(zone) = word("timezone") {
        words.extend(["--tz".to_owned(), zone.to_owned()]);
    }

    words.extend(["--message".to_owned(), format!("Do what schedules/{name}.md says.")]);

    // Without a word about it, the answer goes to whoever wrote last.
    match (platform(schedule), word("to")) {
        (Some(platform), Some(to)) => {
            let to = receiver(schedule, platform, to)?;

            words.extend(
                ["--announce", "--channel", platform, "--to", &to].into_iter().map(str::to_owned),
            );
        }

        _ => words.push("--no-deliver".to_owned()),
    }

    let is_plain = |word: &String| {
        word.chars().all(|one| one.is_ascii_alphanumeric() || " *-_./:=@,+".contains(one))
    };

    if !words.iter().all(is_plain) || words.iter().map(|word| word.len() + 1).sum::<usize>() > 300 {
        return Err(format!(
            "the schedule `{name}` does not fit into one command of OpenClaw. Give it a shorter name, and only write letters, \
             digits, and `-_./:=@,+` in its `timezone` and its `to`"
        ));
    }

    Ok(Command {
        words,
        why: format!(
            "OpenClaw keeps its times itself, and this sets the one of `{name}`. It adds nothing twice"
        ),
        when: "Once, and again when the time or the receiver at the top of its file changes. The Gateway has to run".to_owned(),
    })
}

/// Who gets the answer, as OpenClaw needs it. On Discord, a number alone is a room: <https://docs.openclaw.ai/automation/cron-jobs/delivery>.
fn receiver(schedule: &Block, platform: &str, to: &str) -> Result<String, String> {
    let is_group =
        schedule.listed("channels").any(|channel| channel.words("groups").any(|group| group == to));

    Ok(match (platform, is_group) {
        ("discord", true) => {
            return Err(format!(
                "the schedule `{}` answers in a group on discord, which is a whole server there and no room. Name a person \
                 in `to`",
                schedule.name
            ));
        }

        ("discord", false) if !to.contains(':') => format!("user:{to}"),
        _ => to.to_owned(),
    })
}
