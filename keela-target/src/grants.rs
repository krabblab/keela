//! What an agent may do when a program asks it, in words for the person who agrees to that.

use serde::{Deserialize, Serialize};

use crate::abilities::shown;
use crate::describe::Description;
use crate::names::is_hidden;
use crate::setup::{Block, Field, Place, Value};
use crate::verify::{Finding, owner, verify_for};

/// How many things one agent may do. Nobody reads more before agreeing.
const MOST_POWERS: usize = 20;

/// How many entries may limit it, for the same reason. What it runs would scroll away behind more.
const MOST_LIMITS: usize = 30;

/// How many letters one of them has. A longer one is refused and never cut, because the end of a path says where
/// it leads.
const LONGEST: usize = 200;

/// How many seconds an agent may take at the most, which is a day. Nobody waits longer without a mistake.
const LONGEST_TASK: f64 = 86_400.0;

/// What Keela itself takes care of, and what says nothing about the work.
const FOR_KEELA: [&str; 3] = ["targets", "description", "timeout"];

/// What one agent may do on one target. The agent holds itself to it, and Keela only says so.
///
/// A person reads all of it before agreeing, and the same value decides later what another agent may do. So nothing
/// is compared here that nobody was shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub target: String,
    pub agent: String,

    /// What it may do beyond reading in the folder of the program, as in ``runs `make` ``. The most dangerous comes
    /// first.
    pub powers: Vec<String>,

    /// What takes something away from it.
    pub limits: Vec<Limit>,

    /// What the source wants to limit, and the agent does not.
    pub not_held: Vec<String>,

    /// What else the target has nothing for.
    pub left_out: Vec<String>,
}

/// Something that takes a thing away from an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    /// As in `budget` or `deny.run`.
    what: String,
    value: Value,
    /// Whether it is an option of the target. Then it stands with what the agent may do, and nobody knows whether
    /// another value takes away more.
    is_option: bool,
}

impl Limit {
    /// Whether another one for the same thing takes away as much as this one.
    fn is_kept_by(&self, other: &Self) -> bool {
        if self.what != other.what || self.is_option != other.is_option {
            return false;
        }

        let has_all =
            |some: &Value, all: &Value| some.items().all(|item| all.items().any(|one| one == item));

        match (&self.value, &other.value) {
            (Value::Usd(most), Value::Usd(own)) => {
                most == own
                    || matches!((most.parse::<f64>(), own.parse::<f64>()), (Ok(most), Ok(own)) if own <= most)
            }

            _ if self.is_option => self.value == other.value,

            // A list of tools allows, and all the others refuse.
            (tools, own) if self.what == "tools" => has_all(own, tools),
            (refused, own) => has_all(refused, own),
        }
    }

    /// The limit in words, or nothing when it stands with what the agent may do.
    fn shown(&self) -> Option<String> {
        if self.is_option {
            return None;
        }

        let Self { what, value, .. } = self;
        let items: Vec<_> = value.items().filter_map(Value::as_text).map(quoted).collect();

        Some(match value {
            Value::Usd(most) => format!("costs at most {most} USD each time"),
            _ if what == "tools" && items.is_empty() => "has no tools".to_owned(),
            _ if what == "tools" => format!("has only the tools {}", items.join(", ")),

            // Nobody answers an agent that is asked, so what it would ask about does not happen.
            _ => {
                let kind = what.split_once('.').map_or(&**what, |(_, kind)| kind);
                let does = ACTIONS.iter().find(|(of, _)| *of == kind).map_or("", |(_, does)| does);

                format!("never {does}{}", items.join(", "))
            }
        })
    }
}

impl Grant {
    /// Whether it may run commands, which can do more than any list says.
    pub fn runs_commands(&self) -> bool {
        self.powers.iter().any(|power| power.starts_with(RUNS) || power == ANYTHING)
    }

    /// The files and folders that it may change, as they stand in the source.
    pub fn changes(&self) -> impl Iterator<Item = &str> {
        let paths = self.powers.iter().filter_map(|power| power.strip_prefix(CHANGES));

        // None of them has a backtick in it.
        paths.filter_map(|path| path.strip_prefix('`')?.split('`').next())
    }

    /// What it may do in a folder, in one line. The folder is in words, because nobody knows it before a program runs.
    pub fn does(&self, folder: &str) -> String {
        let (reads, others): (Vec<_>, Vec<_>) =
            self.powers.iter().partition(|power| power.starts_with(READS));

        let mut does: Vec<_> = others.into_iter().cloned().collect();

        if reads.iter().any(|power| *power == READS_ANYWHERE) {
            does.push(READS_ANYWHERE.to_owned());
        } else {
            let more = reads.iter().map(|power| format!(" and {}", &power[READS.len()..]));

            does.push(format!("{READS}everything in {folder}{}", more.collect::<String>()));
        }

        does.join(", ")
    }

    /// The limits in words, each with what it takes away.
    pub fn is_limited(&self) -> Vec<String> {
        self.limits.iter().filter_map(Limit::shown).collect()
    }

    /// How many letters a person reads about it.
    pub fn length(&self) -> usize {
        let Self { agent, not_held, left_out, .. } = self;

        [agent.clone(), self.does("")]
            .iter()
            .chain(&self.is_limited())
            .chain(not_held)
            .chain(left_out)
            .map(|text| text.chars().count())
            .sum()
    }

    /// What every other agent may do that is only made while the program runs. It has no name.
    pub fn is_for_others(&self) -> bool {
        self.agent.is_empty()
    }

    /// What an agent may do that none of these agents may, in words that go on after "that". It is compared with
    /// one after another, because nobody was shown an agent that has something of each.
    pub fn beyond<'g>(&self, shown: impl Iterator<Item = &'g Self>) -> Option<String> {
        let shown = shown.filter(|shown| shown.target == self.target);

        let mut closest: Option<((usize, usize), Vec<String>)> = None;

        for shown in shown {
            let more = self.beyond_one(shown);

            if more.is_empty() {
                return None;
            }

            // The one that may do nearly the same says best what is missing.
            let powers = self.powers.iter().filter(|power| !shown.powers.contains(power)).count();
            let rank = (powers, more.len());

            if closest.as_ref().is_none_or(|(before, _)| rank < *before) {
                closest = Some((rank, more));
            }
        }

        let more = closest.and_then(|(_, more)| more.into_iter().next());

        Some(more.unwrap_or_else(|| format!("`{}` is asked", self.agent)))
    }

    fn beyond_one(&self, shown: &Self) -> Vec<String> {
        let agent = &self.agent;

        let powers = self
            .powers
            .iter()
            .filter(|power| !shown.powers.contains(power))
            .map(|power| format!("`{agent}` {power}"));

        let gaps = |own: &[String], shown: &[String]| -> Vec<String> {
            own.iter().filter(|gap| !shown.contains(gap)).cloned().collect()
        };

        let gaps =
            [gaps(&self.not_held, &shown.not_held), gaps(&self.left_out, &shown.left_out)].concat();

        let looser = shown
            .limits
            .iter()
            .filter(|limit| !self.limits.iter().any(|own| limit.is_kept_by(own)))
            .map(|limit| format!("`{agent}` has a looser `{}`", limit.what));

        powers
            .chain(gaps.into_iter().map(|gap| format!("`{agent}` goes without {gap}")))
            .chain(looser)
            .collect()
    }
}

/// A text of a program between backticks. Letters of other scripts can look like plain ones, so they are named.
pub fn quoted(text: &str) -> String {
    /// So many are enough to look twice.
    const MOST_NAMED: usize = 3;

    // What nobody can see is replaced anyway, and stands for nothing else then.
    let is_odd = |letter: &char| {
        !letter.is_ascii() && !is_hidden(*letter) && *letter != char::REPLACEMENT_CHARACTER
    };

    let mut odd: Vec<_> = text.chars().filter(is_odd).collect();

    odd.sort_unstable();
    odd.dedup();

    if odd.is_empty() {
        return format!("`{text}`");
    }

    let more = if odd.len() > MOST_NAMED { ", and others" } else { "" };

    let odd: Vec<_> =
        odd.iter().take(MOST_NAMED).map(|letter| format!("U+{:04X}", u32::from(*letter))).collect();

    format!("`{text}` (with {}{more}, which can look like other letters)", odd.join(", "))
}

const RUNS: &str = "runs ";
const CHANGES: &str = "changes ";
const CONNECTS: &str = "connects to ";

/// What an agent may do when its plugin does not say that it only reads.
const ANYTHING: &str = "changes and runs anything";

const READS: &str = "reads ";
const READS_ANYWHERE: &str = "reads anything that you can";

/// What each field of `allow`, `confirm`, and `deny` is about.
const ACTIONS: [(&str, &str); 4] =
    [("run", RUNS), ("write", CHANGES), ("connect", CONNECTS), ("read", READS)];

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

            if block == self.name && asks.limits.contains(&field.name) && is_nothing(&field.value) {
                mistakes.push(Finding {
                    place: field.place,
                    message: format!(
                        "`{}` is a limit, so it has to be more than nothing",
                        field.name
                    ),
                    help: "Write more, or leave it out".to_owned(),
                });
            }

            if block == self.name && !counts {
                let gap = format!("`{}`", field.name);

                if asks.limits.contains(&field.name) {
                    not_held.push(gap)
                } else {
                    left_out.push(gap)
                }
            }
        }

        let (limits, unreadable) = limits(&agent, &target, &asks.limits);

        mistakes.extend(unreadable.into_iter().map(unread));

        for (field, power) in powers_of(&agent, &target) {
            if let Some(power) = power.filter(|power| power.chars().count() <= LONGEST) {
                powers.push(power);
            } else {
                mistakes.push(unread(field));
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

        let entries: usize = limits
            .iter()
            .filter(|limit| !limit.is_option)
            .map(|limit| limit.value.items().count())
            .sum();

        if entries > MOST_LIMITS {
            mistakes.push(Finding {
                place: agent.place,
                message: format!(
                    "{entries} entries limit this agent, and nobody reads more than {MOST_LIMITS} before agreeing"
                ),
                help: "Allow less in place of refusing more, or split the work between agents".to_owned(),
            });
        }

        if !mistakes.is_empty() {
            return Some(Err(mistakes));
        }

        Some(Ok(Grant {
            target: self.name.clone(),
            limits,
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

/// Whether a number leaves nothing. Some agents take that for no limit.
fn is_nothing(value: &Value) -> bool {
    match value {
        Value::Int(number) => *number <= 0,
        Value::Decimal(digits) => digits.parse::<f64>().is_ok_and(|number| number <= 0.0),
        _ => false,
    }
}

fn unread(field: &Field) -> Finding {
    Finding {
        place: field.place,
        message: "nobody could read this before agreeing to it".to_owned(),
        help: format!("Write up to {LONGEST} letters in one line, without a backtick"),
    }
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
            .map(|(field, item)| {
                (field, is_readable(item).then(|| format!("{does}{}", quoted(item))))
            })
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
        allowed("write", CHANGES, |_| true),
        allowed("connect", CONNECTS, |_| true),
        allowed("read", READS, is_outside),
    ]
    .concat()
}

/// Whether a path leads out of the folder of the program, where an agent can read anyway.
fn is_outside(path: &str) -> bool {
    path.starts_with(['/', '\\', '~', '$'])
        || path.contains([':', '%'])
        || path.split(['/', '\\']).any(|part| part == "..")
}

/// Whether nothing in it can mislead whoever reads the line it stands in.
fn is_readable(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(|letter| letter == '`' || is_hidden(letter))
}

/// Everything that takes something away from an agent, and the fields that nobody could read. What the target does
/// not hold was found before.
fn limits<'a>(
    agent: &'a Block,
    target: &Description,
    options: &[String],
) -> (Vec<Limit>, Vec<&'a Field>) {
    let is_held = |of: &str, field: &Field| target.feature(of, &field.name).is_some();

    let own = agent
        .fields
        .iter()
        .filter(|field| matches!(&*field.name, "tools" | "budget") && is_held("agent", field))
        .map(|field| (field.name.clone(), field, false));

    let inner = inner_fields(agent).filter_map(|(kind, field)| {
        let is_refusal =
            matches!(kind, "confirm" | "deny") && is_held(&format!("agent.{kind}"), field);

        let is_option = kind == target.name
            && options.contains(&field.name)
            && target.options_of("agent").any(|option| option.name == field.name);

        let what = if is_option { field.name.clone() } else { format!("{kind}.{}", field.name) };

        (is_refusal || is_option).then_some((what, field, is_option))
    });

    let found: Vec<_> = own.chain(inner).collect();

    let is_read = |field: &Field| {
        field
            .value
            .items()
            .filter_map(Value::as_text)
            .all(|item| is_readable(item) && item.chars().count() <= LONGEST)
    };

    let unread = found.iter().filter(|(_, field, is_option)| !is_option && !is_read(field));
    let unread = unread.map(|(_, field, _)| *field).collect();

    let limits = found.into_iter().map(|(what, field, is_option)| Limit {
        what,
        value: field.value.clone(),
        is_option,
    });

    (limits.collect(), unread)
}
