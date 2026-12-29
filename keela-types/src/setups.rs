//! What the blocks of a setup hold: each field with its type, and what it is for.
//!
//! None of it belongs to one vendor. What only one target has is described by its plugin.

use crate::types::{Kind, Type, Words};

/// A field of a block.
#[derive(Debug, Clone, Copy)]
pub struct BlockField {
    pub name: &'static str,
    pub of: fn() -> Type,
    /// Whether the block says nothing without it.
    pub is_needed: bool,
    /// What it is for, for people.
    pub note: &'static str,
}

/// Every word that stands by itself, but the names of targets.
pub const WORDS: [(Words, &str, &str); 12] = [
    (Words::Tool, "read", "Reads files"),
    (Words::Tool, "search", "Finds files, and text in them"),
    (Words::Tool, "edit", "Writes and changes files"),
    (Words::Tool, "run", "Runs commands"),
    (Words::Tool, "fetch", "Reads a page of the web"),
    (Words::Tool, "web_search", "Searches the web"),
    (Words::Event, "start", "Somebody begins to work with the agent"),
    (Words::Event, "prompt", "Somebody sent a message"),
    (Words::Event, "before_tool", "The agent is about to use a tool"),
    (Words::Event, "after_tool", "The agent used a tool"),
    (Words::Event, "finish", "The agent is done with its answer"),
    (Words::Event, "end", "Nobody works with the agent any more"),
];

const fn field(name: &'static str, of: fn() -> Type, note: &'static str) -> BlockField {
    BlockField { name, of, is_needed: false, note }
}

const fn needed(name: &'static str, of: fn() -> Type, note: &'static str) -> BlockField {
    BlockField { name, of, is_needed: true, note }
}

fn text() -> Type {
    Type::Text
}

fn texts() -> Type {
    Type::list(Type::Text)
}

fn secrets() -> Type {
    Type::map(Type::Secret)
}

fn duration() -> Type {
    Type::Amount(crate::units::Measure::Duration)
}

fn tools() -> Type {
    Type::list(Type::Word(Words::Tool))
}

fn targets() -> Type {
    Type::list(Type::Word(Words::Target))
}

fn event() -> Type {
    Type::Word(Words::Event)
}

fn yes_or_no() -> Type {
    Type::Bool
}

fn secret() -> Type {
    Type::Secret
}

fn channels() -> Type {
    Type::list(Type::Block(Kind::Channel))
}

fn schedules() -> Type {
    Type::list(Type::Block(Kind::Schedule))
}

fn agents() -> Type {
    Type::list(Type::Block(Kind::Agent))
}

fn skills() -> Type {
    Type::list(Type::Block(Kind::Skill))
}

fn hooks() -> Type {
    Type::list(Type::Block(Kind::Hook))
}

fn servers() -> Type {
    Type::list(Type::Block(Kind::Mcp))
}

const AGENT: &[BlockField] = &[
    field("targets", targets, "Where it goes, such as the agents installed here"),
    field("description", text, "What it is good at, so that others know when to ask it"),
    field("instructions", text, "What it has to know and do each time"),
    field("model", text, "The model it thinks with, by the name that the target uses"),
    field("tools", tools, "The only tools it has. Without this it has all of them"),
    field("skills", skills, "What it can look up when a task needs it"),
    field("mcp", servers, "The servers that give it more tools"),
    field("hooks", hooks, "Commands that run whenever something happens"),
    field("agents", agents, "Other agents that it can hand work to"),
];

const SETUP: &[BlockField] = &[
    field("targets", targets, "Where it goes, such as the agents installed here"),
    field("instructions", text, "What to know and do in every conversation"),
    field("model", text, "The model to think with, by the name that the target uses"),
    field("tools", tools, "The only tools there are. Without this there are all of them"),
    field("skills", skills, "What can be looked up when a task needs it"),
    field("mcp", servers, "The servers that give it more tools"),
    field("hooks", hooks, "Commands that run whenever something happens"),
    field("agents", agents, "The agents that work can be handed to"),
    field("channels", channels, "Where people write to it, such as a chat"),
    field("schedules", schedules, "What it does by itself at some time"),
    field("memory", yes_or_no, "Whether it remembers things from one conversation to the next"),
];

const SKILL: &[BlockField] = &[
    needed("description", text, "When to use it, which is all that an agent sees at first"),
    needed("instructions", text, "What to do then"),
    field("files", files, "More files that belong to it, by their paths inside of the skill"),
];

fn files() -> Type {
    Type::map(Type::Text)
}

const HOOK: &[BlockField] = &[
    needed("on", event, "When it runs"),
    needed("run", text, "The command, as one would type it in a shell"),
    field("tools", tools, "The only tools it runs for, before or after one of them"),
    field("timeout", duration, "How long it may take"),
];

const MCP: &[BlockField] = &[
    field("run", texts, "The command that starts it here, and then what the command gets"),
    field("environment", secrets, "What the command finds in its environment"),
    field("url", text, "The address of a server elsewhere"),
    field("headers", secrets, "What is sent to that address each time, such as a key"),
];

const CHANNEL: &[BlockField] = &[
    needed("platform", text, "Which chat it is, by the name that the target uses"),
    field("token", secret, "The secret that the platform gives for it"),
    field("people", texts, "Who can write to it alone, by their IDs there"),
    field("groups", texts, "The groups where everybody can write to it, by their IDs there"),
    field(
        "mention",
        yes_or_no,
        "Whether somebody in a group has to name it to get an answer. Without this they have to",
    ),
];

const SCHEDULE: &[BlockField] = &[
    needed("cron", text, "When it runs: minute, hour, day, month, and day of the week"),
    needed("instructions", text, "What to do then"),
    field("timezone", text, "Where the time is that one, such as `Europe/Rome`"),
    field(
        "channels",
        channels,
        "The one where the answer goes. Without it, the answer stays with the target",
    ),
    field("to", text, "Who gets the answer: one of the people or groups of that channel"),
];

const PERMISSION: &[BlockField] = &[
    field("read", texts, "Files and folders to read"),
    field("write", texts, "Files and folders to write and change"),
    field("run", texts, "Commands to run"),
    field("connect", texts, "Hosts to connect to"),
];

pub fn fields_of(kind: Kind) -> &'static [BlockField] {
    match kind {
        Kind::Agent => AGENT,
        Kind::Setup => SETUP,
        Kind::Skill => SKILL,
        Kind::Hook => HOOK,
        Kind::Mcp => MCP,
        Kind::Channel => CHANNEL,
        Kind::Schedule => SCHEDULE,
    }
}

/// The fields of `allow`, `confirm`, and `deny` in an agent or a setup.
pub fn permission_fields() -> &'static [BlockField] {
    PERMISSION
}
