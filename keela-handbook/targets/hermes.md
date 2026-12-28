# Hermes

The plugin `keela-plugin-hermes` sets up [Hermes](https://hermes-agent.nousresearch.com/docs), an assistant that is always there and that you write to from
your chats. A setup names it as `hermes`. It is made for the version 1.1.1.

It is always for one person, so every command needs `--home`. In a project, Hermes reads the `AGENTS.md` that other targets write.

**Whoever can write to it can do what it can,** on your machine and with your accounts. Read [Who Can Write To It](#who-can-write-to-it) before you add
a channel.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-plugin-hermes
keela target add target/release/keela-plugin-hermes
```

Keela does not install Hermes itself, because it has no finished program with a checksum. When it is not there, `keela plan` shows you the official command. [Install it](https://hermes-agent.nousresearch.com/docs/getting-started/installation) first, and give it your
provider with `hermes setup`. Keela never sees your keys for it.

## Begin With What You Have

```bash
keela export hermes --home --output hermes.keela
keela check hermes.keela
keela plan hermes.keela --home
keela apply hermes.keela --home
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove hermes.keela --home
```

[Commands](../commands.md) says more about each.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Copy your setup first. Then take out what `keela plan` names, entry by entry, until nothing is in the way. Leave the
files where they are: they also have what the setup leaves out, such as your keys.

**A job is not in the way.** The setup makes one of its own, and both would run. The export names the command that takes yours out.

## An Example

```keela
channel family {
  platform = "telegram"
  token = secret("FAMILY_TOKEN")
  people = ["12345678", "23456789"]
  groups = ["-100200300"]
}

schedule morning {
  cron = "0 8 * * 1-5"
  timezone = "Europe/Rome"
  instructions = "Tell me what is in my calendar today, in three lines."
  channels = [family]
  to = "12345678"
}

mcp calendar {
  run = ["npx", "-y", "@example/calendar"]
  environment = { "CALENDAR_KEY" = secret("CALENDAR_KEY") }
  hermes { hidden_tools = ["delete_event"] }
}

pub setup home {
  targets = [hermes]
  instructions = "Answer in one paragraph."
  model = "anthropic/claude-sonnet-5-5"
  mcp = [calendar]
  channels = [family]
  schedules = [morning]
  memory = true

  hermes {
    provider = "openrouter"
    approvals = "manual"
  }
}
```

After the apply, the Gateway has to start again to find the new channel:

```text
hermes gateway restart
```

## Where Everything Goes

| In Keela | At home |
| --- | --- |
| `instructions` of a setup | A part of `~/.hermes/SOUL.md` |
| `model`, `memory`, `mcp`, and options | `~/.hermes/config.yaml` |
| `skill` | `~/.hermes/skills/NAME/` |
| `channel`, and the values of all secrets | `~/.hermes/.env` |
| `schedule` | A job in `~/.hermes/cron/jobs.json` |

On Windows, and with `HERMES_HOME` or a profile, Hermes has its folder elsewhere. Then say where it is with [`keela folder add`](../commands.md#a-folder-somewhere-else),
as in `keela folder add .hermes PATH`. In
each of these files but those of a skill, Keela only changes its own part.

- **`SOUL.md` says who the agent is.** Hermes writes one when it first runs. Without that file, only your instructions would be in it, and they take the
  place of what Hermes says about itself. So run Hermes once before the first `keela apply`.
- **What it knows and remembers is its own.** Keela never reads, changes, or exports `memories/` or its conversations.
- **Hermes writes `config.yaml`, too,** for instance with `hermes config set`. `keela plan` shows what it changed as your change.
- **Keela refuses a file that programs could read in different ways,** and says which line it is.
- **A variable of your shell** does not change what stands in `.env`. Hermes takes the one in the file.

### Secrets

In `config.yaml`, there is only the name of a variable, such as `${HERMES_CUSTOM_KEELA_CALENDAR_KEY_API_KEY}` for `secret("CALENDAR_KEY")`. The value is in `.env` under that name, and Keela makes that file for you
alone. So a secret never becomes a variable that means something to Hermes, such as one that starts a channel. Hermes also takes a variable with such a name away from each command that its agent runs, and only the server gets it. It also takes
each letter that is not ASCII, such as an `é`, out of such a value, so a secret of a server cannot have one. **The value of a secret
cannot have `${` in it,** because Hermes would put a variable in its place. The same is so for every text in the settings, and Keela refuses it.

The token of a channel stands under the name that Hermes looks for, such as `TELEGRAM_BOT_TOKEN`.

## Who Can Write To It

By itself, Hermes gives a stranger who writes to it a code, and lets them in once somebody types it into `hermes pairing approve`. With a channel of Keela, strangers hear nothing there.
Only those who are named get an answer:

| Platform | Its `token` | `people` | `groups` |
| --- | --- | --- | --- |
| `telegram` | The one of its bot | The number of a person | The number of a group, with its `-` |
| `discord` | The one of its bot | The number of a person | Not possible |
| `whatsapp` | None | A phone number, as in `+391234567890` | Not possible |

- **A channel needs somebody in `people`.** Without a list of people, a setting for all platforms decides, and that can let in everybody.
- **On Telegram, everybody in a group of `groups` gets an answer,** also who joins it later. They have to name it or answer one of its messages, unless you write `mention = false`. In every other group, it answers nobody,
  not even `people`.
- **On Discord and WhatsApp, it answers only alone.** Hermes looks at each person in a group there, so a group for everybody in it cannot be written next to a list of people.
- **Whoever was let in with a code before stays in,** because Hermes keeps them in a list of its own. `hermes pairing list` shows them, and
  `hermes pairing revoke` takes one out.
- **Each value of a list is written out.** Where nobody is meant, the file says `none`, because Hermes takes an empty value for one that is not there.
- **People for every platform are not possible next to a channel.** Hermes adds those of `GATEWAY_ALLOWED_USERS` to each list, so Keela writes `none` there. When you have that
  variable already, it is in the way. Put its people into a channel, or into the list of the platform that they are for.
- **That `none` counts for platforms that you set up by yourself, too,** such as Slack. One without a list of people in `.env` answers nobody new there, gives no codes, and does not look
  at `GATEWAY_ALLOW_ALL_USERS` any more. Give it a list of its own there.
- **There is one bot for each platform.** Two channels for the same one are a mistake.
- **An ID that is none is refused,** such as `@ada`, or `*`, which stands for everybody.
- **Other settings of yours still count.** `platforms` in your `config.yaml` can turn a channel off, and `free_response_chats` names groups in which nobody has to name it. `unauthorized_dm_behavior: pair` below `gateway.telegram.extra` gives
  strangers codes again. With `allow_from` for WhatsApp, only people who are in both
  lists get an answer. `keela plan`
  does not see that.

WhatsApp has no token. After the apply, sign in with your phone:

```bash
hermes whatsapp
```

Slack is not there yet, because its bot needs two tokens. Signal is not there yet either, because it needs a server of its own and the phone number of the bot.

Also think about what a message could make it do. By itself, Hermes runs commands, and a model decides which of them look dangerous enough to ask you about. `approvals = "manual"` asks you about each that looks dangerous, `denied_commands`
names some that never run, and `disabled_toolsets = ["terminal", "code_execution"]` takes commands away. None of these is a wall: [its documentation](https://hermes-agent.nousresearch.com/docs/user-guide/security)
says how to run it in a container.

## Schedules

A schedule is a job of Hermes, with an ID such as `keela-morning-1a2b3c4d`. Hermes keeps when it ran in the same record. Keela changes only the time, the
instructions, the name, the time zone, and the receiver.

- **Hermes looks at the file each minute,** so a new schedule needs no command. It runs while the Gateway does.
- **Keela waits for Hermes, and Hermes for Keela.** Both hold the same lock while they change the file. When it is held for more than five seconds, `keela apply` ends without a change.
- **Another `cron` or `timezone` makes another job.** Hermes would wait for the old time once more, which can be weeks away. So the end of the ID stands for the time, and the plan
  shows one job less and a new one.
- **When you take a schedule out of a setup,** its job goes, with what Hermes wrote about it.
- **Without `to`, nobody gets the answer.** It is in `~/.hermes/cron/output/`.
- **An answer goes only to Telegram,** to one of `people` or `groups` of the channel. For the other platforms, Hermes has no safe way to name one person.
- **Without `timezone`,** the time is that of the machine, or the one of the option `timezone`. When that one changes, the next run can still be at the old time.
- **Hermes and its agent can change a job, too.** `keela plan` shows that for what the setup says, and not for what somebody adds, such as a `script` or another model, and not when it is paused with
  `hermes cron pause`. `hermes cron list` shows all of it.
- **When you changed the time with `hermes cron edit`,** `keela apply` with the `--overwrite` that it names has the one of the setup in the file again, but Hermes still waits for the other time once. So change it back with
  `hermes cron edit ID --schedule "0 8 * * *"`, with the `cron` of the setup. To keep the new time, write it into the setup, apply, and take the old job out with
  `hermes cron remove ID`: what you edited in it stays there, and is no whole job any more.
- **In a job, nobody is there to agree.** A command that looks dangerous does not run, unless you have `approvals = "off"`, or `approvals.cron_mode: approve` in your own settings.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `model` | `model.default`. How it is written depends on the `provider` |
| `memory` | `memory.memory_enabled` and `memory.user_profile_enabled` |
| `url` of a server | `url` |
| `run` of a server | `command` and `args` |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` also reports `agents`, `hooks`, and `tools` of a whole setup. Hermes starts its own helpers, and a hook is a program that it loads. For `tools`, use the options.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one, such as a token for WhatsApp or
a `*` in `hidden_tools` next to `tools`.

## Options

These go into a block `hermes { ... }` inside of the block that they are for.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `provider` | `String` | Who runs the model, such as `openrouter` or `anthropic`. Without it, Hermes finds out by the keys that it has |
| `setup` | `reasoning_effort` | `"none"`, `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`, `"ultra"` | How much a model thinks before it answers |
| `setup` | `disabled_toolsets` | `List<String>` | Groups of tools that it never has, such as `terminal` or `browser` |
| `setup` | `approvals` | `"manual"`, `"smart"`, `"off"` | What happens with a command that looks dangerous: a person decides, a model does and asks when it is not sure, or nobody. Without it, `smart` |
| `setup` | `denied_commands` | `List<String>` | Commands that never run, also when somebody agrees. A `*` stands for anything |
| `setup` | `memory_approval` | `Bool` | Whether it asks before it remembers something. Without it, no |
| `setup` | `timezone` | `String` | Where you are, so that it knows your time, such as `Europe/Rome` |
| `setup` | `max_turns` | `Int` | How many steps it can take before it has to answer. Without it, as many as it needs |
| `skill` | `platforms` | `List<String>` | The only systems where it is there, of `macos`, `linux`, and `windows` |
| `mcp` | `enabled` | `Bool` | Whether Hermes uses it. Without it, yes |
| `mcp` | `tools` | `List<String>` | The only ones of its tools that a model gets, by their names there |
| `mcp` | `hidden_tools` | `List<String>` | Those of its tools that no model gets, by their names there |
| `mcp` | `timeout` | `Int` | How many seconds a tool of it has to answer |
| `mcp` | `trust` | `"full"`, `"untrusted"` | With `untrusted`, a person agrees to each use of a tool. Without it, `full` |

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are `providers`, `platforms`, `terminal`, `plugins`, and `quick_commands`.
- Every value in `.env`. A setup only has the names of the secrets that it needs.
- A channel that lets in people whom the file does not name: with codes, for everybody, or by a name in the place of an ID. The same is so for one on another
  platform, and for rooms and roles on Discord.
- Servers that answer with `sse`, that take a variable outside of `env` and `headers`, or whose filter for tools is not what a setup has for it.
- Jobs that run once, after some time, or with a script, that are paused, or whose answer goes to somebody whom no channel names. What a job has beside a schedule, such as a model or skills of
  its own.
- Skills in the folder of a category, such as `skills/devops/deploy/`. The skills that Hermes brings along are not named, also when you changed one.
- Hooks.

## Sources

Everything here is from the documentation of Hermes: [configuration](https://hermes-agent.nousresearch.com/docs/user-guide/configuration),
[security](https://hermes-agent.nousresearch.com/docs/user-guide/security), [Telegram](https://hermes-agent.nousresearch.com/docs/user-guide/messaging/telegram),
[Discord](https://hermes-agent.nousresearch.com/docs/user-guide/messaging/discord), [WhatsApp](https://hermes-agent.nousresearch.com/docs/user-guide/messaging/whatsapp),
[jobs](https://hermes-agent.nousresearch.com/docs/user-guide/features/cron), [MCP servers](https://hermes-agent.nousresearch.com/docs/reference/mcp-config-reference), and
[skills](https://hermes-agent.nousresearch.com/docs/user-guide/features/skills). Which rule wins over another one, what an empty value means, and what a job needs was read in its
[source](https://github.com/NousResearch/hermes-agent) at version 1.1.1.
