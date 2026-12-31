# Setups

What can stand in an agent and everything around it. `keela check` finds what is wrong with it before anything
changes on a machine.

The examples are for two targets that do not exist: `desk`, which has everything, and `phone`, which has little.

What the main file offers with `pub` is what a target gets, together with everything that it needs. The rest is for
the program alone. Without `targets`, a block is checked and goes nowhere by itself.

## Agents

An `agent` does one kind of work, and others can hand it some. Every field can be left out, and a target then does
what it always does.

```keela
pub agent reviewer {
  targets = [desk, phone]
  description = "Reviews a change before it is merged"
  instructions = "Look for bugs first. Name the file and the line of each one."
  tools = [read, search]
}
```

<!-- fields: agent -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `targets` | `List<Target>` | Where it goes, such as the agents installed here |
| `description` | `String` | What it is good at, so that others know when to ask it |
| `instructions` | `String` | What it has to know and do each time |
| `model` | `String` | The model it thinks with, by the name that the target uses |
| `tools` | `List<Tool>` | The only tools it has. Without this it has all of them |
| `skills` | `List<Skill>` | What it can look up when a task needs it |
| `mcp` | `List<Mcp>` | The servers that give it more tools |
| `hooks` | `List<Hook>` | Commands that run whenever something happens |
| `agents` | `List<Agent>` | Other agents that it can hand work to |

```keela rejected
agent reviewer {
  prompt = "Look for bugs."
  tool = [read]
  tools = [read, serch]
  description = 2
  color = "red"
}
```

```text
2:3: this agent has no field `prompt`. Write `instructions`. What it has to know and do each time
3:3: this agent has no field `tool`. Did you mean `tools`?
4:18: there is no tool `serch`. Did you mean `search`?
5:17: expected a String, found an Int. Put it into a string, as in `"{...}"`
6:3: this agent has no field `color`. It can have `targets`, `description`, `instructions`, `model`, `tools`, `skills` and 3 more. `keela explain agent` shows them
```

An agent takes the names of others, and none can need itself, not even through another one.

```keela rejected
agent first { agents = [second] }
agent second { agents = [first] }
```

```text
1:7: `first` needs itself to get a value, through `second`. Give one of them a value of its own
```

## Setups

A `setup` is for a person: what they work with directly, in every conversation.

```keela
agent reviewer { description = "Reviews a change" }

pub setup mine {
  targets = [desk]
  instructions = "Answer in one paragraph."
  agents = [reviewer]
}
```

<!-- fields: setup -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `targets` | `List<Target>` | Where it goes, such as the agents installed here |
| `instructions` | `String` | What to know and do in every conversation |
| `model` | `String` | The model to think with, by the name that the target uses |
| `tools` | `List<Tool>` | The only tools there are. Without this there are all of them |
| `skills` | `List<Skill>` | What can be looked up when a task needs it |
| `mcp` | `List<Mcp>` | The servers that give it more tools |
| `hooks` | `List<Hook>` | Commands that run whenever something happens |
| `agents` | `List<Agent>` | The agents that work can be handed to |
| `channels` | `List<Channel>` | Where people write to it, such as a chat |
| `schedules` | `List<Schedule>` | What it does by itself at some time |
| `memory` | `Bool` | Whether it remembers things from one conversation to the next |

An agent in a `setup`, or in another agent, goes to the same targets. One that names its own has to name these too.

```keela rejected
agent reviewer { targets = [phone] }

pub setup mine {
  targets = [desk]
  agents = [reviewer]
}
```

```text
1:18: the agent `reviewer` is not for Desk, but `mine` is. Add `desk` to its `targets`, or remove them
```

## Skills

A `skill` is something to look up when a task needs it. Until then an agent sees only its description.

```keela
pub skill releases {
  description = "Use this to publish a new version"
  instructions = "Run `scripts/publish.sh` and wait for it to end."
  files = { "scripts/publish.sh" = "git push --tags" }
}
```

<!-- fields: skill -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `description` | `String`, required | When to use it, which is all that an agent sees at first |
| `instructions` | `String`, required | What to do then |
| `files` | `Map<String, String>` | More files that belong to it, by their paths inside of the skill |

A `skill release_notes` is called `release-notes` for the agent. The [rules that agents share](https://agentskills.io/specification) allow a `-` in the name of a skill, and neither a
`_` nor a capital letter. A word of the language is the other way round. In the source, it stays `release_notes`. A name in quotes stays as you write it, as in `skill "release_notes"`, and
an export keeps the name that a skill has.

Where a field takes the name of a skill as a text, write the one that the agent sees, as in `deny_rules = ["Skill(release-notes)"]` for Claude Code. Keela does not change such a text.

```keela rejected
pub skill releases { instructions = "Publish it." }
```

```text
1:5: this skill has no `description`. Add `description = ...`. When to use it, which is all that an agent sees at first
```

```keela rejected
pub skill releases {
  description = "Use this to publish"
  instructions = "Publish it."
  files = { "../../notes" = "" }
}
```

```text
4:3: "../../notes" is no file inside of the skill. Write a path of plain letters, digits, `-`, `_`, `.`, and spaces, with `/` between its parts, as in `"scripts/check.sh"`
```

## Hooks

A `hook` is a command that runs whenever something happens. It can do everything that the person can who uses
the agent.

```keela
hook tidy {
  on = after_tool
  tools = [edit]
  run = "cargo fmt"
  timeout = 10.seconds
}

pub agent writer { hooks = [tidy] }
```

<!-- fields: hook -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `on` | `Event`, required | When it runs |
| `run` | `String`, required | The command, as one would type it in a shell |
| `tools` | `List<Tool>` | The only tools it runs for, before or after one of them |
| `timeout` | `Duration` | How long it may take |

```keela rejected
hook tidy {
  on = finish
  tools = [edit]
  run = "cargo fmt"
}

pub agent writer { hooks = [tidy] }
```

```text
3:3: this hook does not run because of a tool, so it cannot choose one. Remove `tools`, or write `on = before_tool` or `on = after_tool`
```

## MCP Servers

An `mcp` is a server that gives an agent more tools. It starts here with a command, or has an address elsewhere.

```keela
mcp tickets {
  run = ["npx", "tickets-server"]
  environment = { "TICKETS_TOKEN" = secret("TICKETS_TOKEN") }
}

mcp search {
  url = "https://search.example.com/mcp"
  headers = { "Authorization" = "Bearer {secret("SEARCH_KEY")}" }
}

pub agent helper { mcp = [tickets, search] }
```

<!-- fields: mcp -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `run` | `List<String>` | The command that starts it here, and then what the command gets |
| `environment` | `Map<String, Secret>` | What the command finds in its environment |
| `url` | `String` | The address of a server elsewhere |
| `headers` | `Map<String, Secret>` | What is sent to that address each time, such as a key |

```keela rejected
pub mcp tickets {}

pub mcp search {
  url = "https://search.example.com/mcp"
  environment = { "KEY" = "a" }
}
```

```text
1:5: nothing says where the server `tickets` is. Write `run = [...]` for one that starts here, or `url = "..."` for one elsewhere
5:3: a server elsewhere gets no environment. Write `headers = ...`
```

## Channels

A `channel` is where people write to an agent that is always there, such as a chat. Only those who are named get an
answer. So each channel needs `people` or `groups`, and no sign stands for everybody.

```keela
channel family {
  platform = "telegram"
  token = secret("FAMILY_TOKEN")
  people = ["12345678"]
  groups = ["-100200300"]
}

pub setup home {
  targets = [desk]
  channels = [family]
  memory = true
}
```

<!-- fields: channel -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `platform` | `String`, required | Which chat it is, by the name that the target uses |
| `token` | `Secret` | The secret that the platform gives for it |
| `people` | `List<String>` | Who can write to it alone, by their IDs there |
| `groups` | `List<String>` | The groups where everybody can write to it, by their IDs there |
| `mention` | `Bool` | Whether somebody in a group has to name it to get an answer. Without this they have to |

An ID can be a phone number. It is plain text, so whoever sees the source sees it too.

What an agent remembers is its own. `memory` turns that on or off, and Keela never reads, changes, or exports it.

```keela rejected
channel family {
  platform = "telegram"
  token = "a-token"
  people = ["*"]
}

channel work { platform = "telegram" }

pub setup home {
  targets = [desk]
  channels = [family, work]
}
```

```text
3:3: a token is a secret and nothing else. Name the secret that holds all of it, as in `token = secret("CHAT_TOKEN")`
4:3: "*" is no ID in `people`. Write each one by itself and without spaces. No sign stands for everybody
7:1: the channel `work` names nobody who can write to it. Add `people = ["..."]` or `groups = ["..."]`, with their IDs there
```

## Schedules

A `schedule` is work that an agent begins by itself. Keela only writes it down, and the target has to be running at
that time.

```keela
channel family {
  platform = "telegram"
  token = secret("FAMILY_TOKEN")
  people = ["12345678"]
}

schedule morning {
  cron = "0 8 * * 1-5"
  timezone = "Europe/Rome"
  instructions = "Tell me what is in my calendar today."
  channels = [family]
  to = "12345678"
}

pub setup home {
  targets = [desk]
  channels = [family]
  schedules = [morning]
}
```

<!-- fields: schedule -->

| Field | Takes | What It Is For |
| --- | --- | --- |
| `cron` | `String`, required | When it runs: minute, hour, day, month, and day of the week |
| `instructions` | `String`, required | What to do then |
| `timezone` | `String` | Where the time is that one, such as `Europe/Rome` |
| `channels` | `List<Channel>` | The one where the answer goes. Without it, the answer stays with the target |
| `to` | `String` | Who gets the answer: one of the people or groups of that channel |

`cron` has five parts with a space between them. Each one is a `*` for every time, a number, a range such as `1-5`, or
several of them with commas. A `/` after a `*` or a range takes only some, as in `*/15` for every 15 minutes. Sunday is
0 or 7. Keela does not know which time zones there are, only what a name of one looks like.

```keela rejected
schedule morning {
  cron = "0 25 * * *"
  timezone = "at home"
  instructions = "Tell me what is in my calendar today."
  to = "12345678"
}

pub setup home {
  targets = [desk]
  schedules = [morning]
}
```

```text
2:3: this is no time at which something can begin. Write a minute, an hour, a day, a month, and a day of the week, as in `"0 8 * * 1-5"` for 8:00 from Monday to Friday
3:3: this cannot be the name of a time zone. Write it as in `"Europe/Rome"` or `"UTC"`
5:3: an answer goes to one person or group on one channel. Write both, as in `channels = [family]` and `to = "12345678"`, or neither
```

## Secrets

`secret("NAME")` stands for a value that only the machine knows that applies the setup, from an environment variable or
[a password manager](../commands.md#a-password-manager). Keela never has it, so the
source, what is built from it, and what people share hold the name alone. It is a `Secret`, which only the
`environment` and the `headers` of an `mcp`, and the `token` of a `channel`, take. A text with one in it is a `Secret` too, and every `String` can stand
where one is expected.

Everything else in these fields is plain text, which anyone can read who sees the source or the files made from it. So
write no key there without `secret`.

```keela rejected
const key = secret("SEARCH_KEY")
const token = secret("abc-123")

agent helper { instructions = "Use the key {key}." }

fn main() { print(key) }
```

```text
2:15: this is no name of a secret, and its value does not belong here. Use capital letters, digits, and `_`, as in `secret("API_TOKEN")`
4:31: expected a String, found a Secret. Its value is not known here. Only `environment` and `headers` of an `mcp`, and `token` of a `channel`, take it
6:19: a Secret cannot stand in a text. Its value is not known here. Only `environment` and `headers` of an `mcp`, and `token` of a `channel`, take it
```

## Tools, Events, And Targets

Some words stand by themselves where one of them is expected, because nothing else could be meant. Something in
the program that has the same name comes first. In a `match` they are patterns.

<!-- words -->

| Word | Is A | Means |
| --- | --- | --- |
| `read` | `Tool` | Reads files |
| `search` | `Tool` | Finds files, and text in them |
| `edit` | `Tool` | Writes and changes files |
| `run` | `Tool` | Runs commands |
| `fetch` | `Tool` | Reads a page of the web |
| `web_search` | `Tool` | Searches the web |
| `start` | `Event` | Somebody begins to work with the agent |
| `prompt` | `Event` | Somebody sent a message |
| `before_tool` | `Event` | The agent is about to use a tool |
| `after_tool` | `Event` | The agent used a tool |
| `finish` | `Event` | The agent is done with its answer |
| `end` | `Event` | Nobody works with the agent any more |

A target is an agent, or a platform for them, that Keela can write files for. It has the name that its plugin gives it. [Install the plugin](../plugins.md#install-a-plugin) first.

```keela
const careful: List<Tool> = [read, search]

pub agent reviewer { tools = careful }
pub agent writer { tools = careful.add(edit) }
```

```keela
fn risk(tool: Tool) -> String {
  return match tool {
    read or search => "low"
    _ => "high"
  }
}

fn main() { print(risk(edit)) }
```

```text
high
```

```keela rejected
const careful = [read, search]
```

```text
1:18: nothing here says that `read` is the tool of this name. Say so, as in `const name: List<Tool> = [read]`
1:24: nothing here says that `search` is the tool of this name. Say so, as in `const name: List<Tool> = [search]`
```

## What An Agent May Do

`allow`, `confirm`, and `deny` in an agent or a setup say what it does without a question, what it does once somebody
agrees, and what it never does. `tools` says which tools there are at all, and these say what they may touch: `read`
covers the tools `read` and `search`, `write` is for `edit`, `run` for `run`, and `connect` for `fetch`. Each target has its own way to hold an agent to it, and the plan shows it.

```keela
pub agent writer {
  allow { read = ["."], run = ["git diff"] }
  confirm { run = ["git push"] }
  deny { read = [".env"] }
}
```

<!-- fields: permissions -->

| Block | Says |
| --- | --- |
| `allow` | What it does without a question |
| `confirm` | What it does once somebody agrees |
| `deny` | What it never does |

| Field | Takes | What It Is For |
| --- | --- | --- |
| `read` | `List<String>` | Files and folders to read |
| `write` | `List<String>` | Files and folders to write and change |
| `run` | `List<String>` | Commands to run |
| `connect` | `List<String>` | Hosts to connect to |

The [`allow`](permissions.md) at the top of a file is something else: it is about the program in that file.

## What Only One Target Has

A block with the name of a target holds the fields that only it knows. Other targets do not see it.

Some of these fields keep an agent from something, such as `sandbox = true`. When a setup also goes to a target that does not read one, `keela check`, `keela plan`, and
`keela apply` name it, because the setup can do more there. For Codex, they say that it leaves out `claude_code.sandbox`, which is a limit.

It is a note and no mistake. It is gone once the block for that target has a limit of its own. Whether both keep the agent from the same things is for you to compare. A note stays when the other target has no such limits, as Codex has none for a single agent.

```keela
pub agent reviewer {
  targets = [desk, phone]
  desk { color = "red", turns = 5 }
}
```

```keela rejected
agent reviewer {
  desk { colour = "red" }
  phone { color = "red" }
  tablet { color = "red" }
  skill style {}
}
```

```text
2:10: `desk` has no field `colour`. Did you mean `color`?
3:3: Phone has no fields of its own for this agent. Remove it
4:3: there is no block `tablet` in this agent. It can have `allow`, `confirm`, `deny` and `desk`
5:3: `skill` stands outside of this agent. Move it there, and list its name: `skills = [...]`
```

```keela rejected
pub agent reviewer { desk { color = "pink" } }
```

```text
1:29: `color` cannot be "pink". Write "red", "green" or "blue"
```

## What A Target Lacks

Another agent takes one word: change it in `targets`. Keela leaves out what the new one has nothing for, and
`keela check`, `keela plan`, and `keela apply` name each part with its place in the source. Nothing goes missing without a word.

```keela
hook tidy { on = finish, run = "cargo fmt" }

pub agent writer {
  targets = [desk, phone]
  tools = [read, edit]
  hooks = [tidy]
}
```

Here the phone has no hooks, and no tool that edits. So `keela check` says:

```text
▌ Left Out
└─ phone
   ├─ `edit` in `tools` of the agent `writer` at main.keela:5:3
   └─ `hooks` of the agent `writer` at main.keela:6:3
```

A block that would do nothing without the missing part stays away as a whole, such as a hook on an event that the target does
not have, or a schedule whose answer would reach nobody. An agent that the target cannot take at all stays away together with its
limits.

**Look for hooks that guard something.** Many agents have no hooks, so one on `before_tool`, which can stop a tool, is left out like the
others. Its line then says so, for you to decide whether the agent still belongs there.

A field that a target has only for a home or only for a project is no gap. `keela plan` stops and says where it works.

**A limit is never left out.** Without `tools`, `confirm`, or `deny`, an agent could do more than its setup says. The same is true
for who can write to a `channel`, and for `memory = false`. So these are mistakes until somebody decides:

```keela rejected
pub agent writer {
  targets = [phone]
  deny { read = [".env"] }
}
```

```text
3:10: Phone cannot hold this agent to `deny.read`. Without it more would be possible there, so Keela never leaves it out. Remove it, or take `phone` out of `targets`
```

Some agents need more than others, such as a provider for each agent in Krabb. Write that into the block of the target from the start,
because the others do not look at it.

## Several At Once

A block is a value. Loops and functions can make some, and `with` makes a changed copy. The copy keeps
every field that the change does not name, also in the blocks inside, and it can have another name.

```keela
fn reviewer(language: String) -> Agent {
  return agent "{language}-reviewer" { description = "Reviews {language}" }
}

pub const reviewers = for language in ["rust", "go"] { reviewer(language) }

pub const cheap = reviewer("rust") with { name = "quick-reviewer", model = "small" }
```

Two different agents cannot have the same name in one setup. `Reviewer` and `reviewer` count as the same, because some
systems see one file.

```keela rejected
agent reviewer { description = "Reviews" }

pub const both = [reviewer, reviewer with { model = "small" }]
```

```text
3:29: there is another agent with the name `reviewer`. Give one of them another name. A changed copy gets one with `with { name = "..." }`
```

```keela rejected
pub agent "my reviewer" { description = "Reviews" }
```

```text
1:5: "my reviewer" cannot be the name of this agent. Use up to 64 letters from a to z, digits, `-`, and `_`, because it becomes the name of a file
```

Blocks inside of anything but a list would get lost, so Keela says so.

```keela rejected
pub const all = { "first" = agent "a" {} }
```

```text
1:1: a setup takes blocks and lists of them, and these are inside of something else. Put them into one list, as in `pub const all = [...]`, or remove `pub`
```
