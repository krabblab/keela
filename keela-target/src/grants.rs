//! What an agent may do when a program asks it, in words for the person who agrees to that.

use serde::{Deserialize, Serialize};

use crate::abilities::shown;
use crate::describe::Description;
use crate::names::is_hidden;
use crate::setup::{Block, Field, Place, Value};
use crate::verify::{Finding, owner, verify_for};

/// How many things one agent may do. Nobody reads more before agreeing.
const MOST_POWERS: usize = 20;

/// How many letters one of them has. A longer one is refused and never cut, because the end of a path says where
/// it leads.
const LONGEST: usize = 200;

/// How many seconds an agent may take at the most, which is a day. Nobody waits longer without a mistake.
const LONGEST_TASK: f64 = 86_400.0;

/// What Keela itself takes care of, and what says nothing about the work.
const FOR_KEELA: [&str; 3] = ["targets", "description", "timeout"];

/// What one agent may do on one target. The agent holds itself to it, and Keela only says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub target: String,
    pub agent: String,

    /// What it may do beyond reading in the folder of the program, as in ``runs `make` ``. The most dangerous comes
    /// first.
    pub powers: Vec<String>,

    /// What the source wants to limit, and the agent does not.
    pub not_held: Vec<String>,

    /// What else the target has nothing for.
    pub left_out: Vec<String>,

    /// Everything that says what it may do, word for word. Somebody who agreed is asked again when it changes, also
    /// when the words above stay the same.
    pub limits: String,
}

impl Grant {
    /// Whether it may run commands, which can do more than any list says.
    pub fn runs_commands(&self) -> bool {
        self.powers.iter().any(|power| power.starts_with(RUNS) || power == ANYTHING)
    }

    /// What it may do, in one line.
    pub fn does(&self) -> String {
        // Reading is what every agent may do, and here it is only more of it.
        if self.powers.iter().all(|power| power.starts_with(READS)) {
            let more = self.powers.iter().map(|power| format!(", also {}", &power[READS.len()..]));

            return format!("only reads{}", more.collect::<String>());
        }

        self.powers.join(", ")
    }

    /// What every agent may do on a target that says nothing about itself, which has no name.
    pub fn is_for_others(&self) -> bool {
        self.agent.is_empty()
    }

    /// The first thing that is not in any of the others for the same target, in words that go on after "that".
    pub fn beyond<'g>(&self, others: impl Iterator<Item = &'g Self> + Clone) -> Option<String> {
        let others = others.filter(|other| other.target == self.target);

        let is_new = |list: fn(&Self) -> &[String], one: &String| {
            !others.clone().any(|other| list(other).contains(one))
        };

        let Self { agent, powers, not_held, left_out, .. } = self;

        if let Some(power) = powers.iter().find(|power| is_new(|grant| &grant.powers, power)) {
            return Some(format!("`{agent}` {power}"));
        }

        let gap = not_held
            .iter()
            .find(|gap| is_new(|grant| &grant.not_held, gap))
            .or_else(|| left_out.iter().find(|gap| is_new(|grant| &grant.left_out, gap)))?;

        Some(format!("`{agent}` goes without {gap}"))
    }
}

const RUNS: &str = "runs ";

/// What an agent may do when its plugin does not say that it only reads.
const ANYTHING: &str = "changes and runs anything";

const READS: &str = "reads ";
const READS_ANYWHERE: &str = "reads anything that you can";

impl Description {
    /// What an agent may do on this target that says nothing, such as one that a function makes.
    pub fn grant_for_others(&self) -> Option<Grant> {
        let agent = Block {
            kind: "agent".to_owned(),
            name: "other".to_owned(),
            fields: Vec::new(),
            place: Place::default(),
        };

        self.grant(&agent)?.ok().map(|grant| Grant { agent: String::new(), ..grant })
    }

    /// What an agent may do when it is asked on this target, or what keeps it from being asked. There is nothing when
    /// the target cannot ask any.
    pub fn grant(&self, agent: &Block) -> Option<Result<Grant, Vec<Finding>>> {
        let (asks, target) = (self.asks.as_ref()?, self.when_asked()?);
        let mut agent = agent.clone();
        let time = agent.field("timeout").and_then(mistake_in_time);

        agent.fields.retain(|field| !FOR_KEELA.contains(&field.name.as_str()));

        let of_agent = owner(&agent);
        let found = verify_for(std::slice::from_ref(&agent), &target, None);
        let mut mistakes = found.mistakes;

        mistakes.extend(time);

        let gaps = found.omitted.into_iter().map(|omission| {
            omission.what.strip_suffix(&of_agent).map(str::to_owned).unwrap_or(omission.what)
        });

        let (mut not_held, mut left_out): (Vec<_>, Vec<_>) =
            gaps.partition(|gap| gap.as_str() == "`budget`");

        // What nobody promises can happen, so it is no gap that a source could accept for itself.
        let mut powers: Vec<_> = [(asks.only_reads, ANYTHING), (asks.stays_inside, READS_ANYWHERE)]
            .into_iter()
            .filter(|(is_promised, _)| !is_promised)
            .map(|(_, power)| power.to_owned())
            .collect();

        for (block, field) in inner_fields(&agent) {
            let counts = target.options_of("agent").any(|option| option.name == field.name);

            if block == self.name && !counts {
                let gap = format!("`{}`", field.name);

                if asks.limits.contains(&field.name) {
                    not_held.push(gap)
                } else {
                    left_out.push(gap)
                }
            }
        }

        for (field, power) in powers_of(&agent, &target) {
            if let Some(power) = power.filter(|power| power.chars().count() <= LONGEST) {
                powers.push(power);
            } else {
                mistakes.push(Finding {
                    place: field.place,
                    message: "nobody could read this before agreeing to it".to_owned(),
                    help: format!("Write up to {LONGEST} letters in one line, without a backtick"),
                });
            }
        }

        if powers.len() > MOST_POWERS {
            mistakes.push(Finding {
                place: agent.place,
                message: format!(
                    "this agent may do {} things, and nobody reads more than {MOST_POWERS} before agreeing",
                    powers.len()
                ),
                help: "Name a folder in place of its files, or split the work between agents".to_owned(),
            });
        }

        if !mistakes.is_empty() {
            return Some(Err(mistakes));
        }

        Some(Ok(Grant {
            target: self.name.clone(),
            limits: limits(&agent, &self.name),
            agent: agent.name,
            powers,
            not_held,
            left_out,
        }))
    }
}

/// What is wrong with how long an agent may take. Keela holds it, so it is the same for each target.
fn mistake_in_time(field: &Field) -> Option<Finding> {
    let Value::Duration(seconds) = &field.value else {
        return None;
    };

    let is_fine = seconds.parse().is_ok_and(|time| 0.0 < time && time <= LONGEST_TASK);

    (!is_fine).then(|| Finding {
        place: field.place,
        message: "the `timeout` of an agent that is asked is more than nothing, and at most 1 day"
            .to_owned(),
        help: "Write another one, as in `timeout = 30.minutes`".to_owned(),
    })
}

/// The fields of the blocks inside of an agent, each with the kind of its block.
fn inner_fields(agent: &Block) -> impl Iterator<Item = (&str, &Field)> {
    agent
        .fields
        .iter()
        .filter_map(|field| field.value.as_block())
        .flat_map(|block| block.fields.iter().map(|field| (block.kind.as_str(), field)))
}

/// What an agent may do, with the field that says so. There is no text for what nobody could read safely.
type Power<'a> = (&'a Field, Option<String>);

/// Everything that an agent may do beyond reading, as far as the target passes it on.
fn powers_of<'a>(agent: &'a Block, target: &Description) -> Vec<Power<'a>> {
    let allowed = |name: &str, does: &str, counts: fn(&str) -> bool| -> Vec<Power<'a>> {
        let is_passed_on = target.feature("agent.allow", name).is_some();

        inner_fields(agent)
            .filter(|(kind, field)| is_passed_on && *kind == "allow" && field.name == name)
            .flat_map(|(_, field)| field.value.items().map(move |item| (field, item)))
            .filter_map(|(field, item)| Some((field, item.as_text()?)))
            .filter(|(_, item)| counts(item))
            .map(|(field, item)| (field, is_readable(item).then(|| format!("{does}`{item}`"))))
            .collect()
    };

    let options = inner_fields(agent)
        .filter(|(kind, _)| *kind == target.name)
        .filter(|(_, field)| target.options_of("agent").any(|option| option.name == field.name))
        .map(|(_, field)| {
            let power = format!("sets `{}` to {}", field.name, shown(&field.value));

            (field, Some(power).filter(|power| !power.contains(is_hidden)))
        });

    // Nobody but the plugin knows what an option does, so it stands before all but the commands.
    [
        allowed("run", RUNS, |_| true),
        options.collect(),
        allowed("write", "changes ", |_| true),
        allowed("connect", "connects to ", |_| true),
        allowed("read", READS, is_outside),
    ]
    .concat()
}

/// Whether a path leads out of the folder of the program, where an agent can read anyway.
fn is_outside(path: &str) -> bool {
    path.starts_with(['/', '\\', '~', '$'])
        || path.contains(':')
        || path.split(['/', '\\']).any(|part| part == "..")
}

/// Whether nothing in it can mislead whoever reads the line it stands in.
fn is_readable(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(|letter| letter == '`' || is_hidden(letter))
}

/// Whatever holds or widens an agent, in one text.
fn limits(agent: &Block, target: &str) -> String {
    let counts = |field: &&Field| match &field.value {
        Value::Block(block) => ["allow", "confirm", "deny", target].contains(&&*block.kind),
        _ => matches!(&*field.name, "tools" | "budget"),
    };

    let fields: Vec<_> = agent.fields.iter().filter(counts).collect();

    serde_json::to_string(&fields).expect("a field has only text and numbers")
}
