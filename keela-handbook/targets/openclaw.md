# OpenClaw

The plugin `keela-plugin-openclaw` sets up [OpenClaw](https://docs.openclaw.ai), an assistant that is always there and that you write to from your chats. A setup names it as
`openclaw`. It is made for the version 2026.12.21.

It is always for one person, so every command needs `--home`. OpenClaw has no settings for a project.

**Whoever can write to it can do what it can,** on your machine and with your accounts. Read [Who Can Write To It](#who-can-write-to-it) before you add
a channel.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-plugin-openclaw
keela target add target/release/keela-plugin-openclaw
```

Keela does not install OpenClaw itself, because it has no finished program with a checksum. When it is not there, `keela plan` shows you the official command. [Install it](https://docs.openclaw.ai/install) first, and give it your provider with `openclaw onboard`.
Keela never sees your keys for it.

## Begin With What You Have

```bash
keela export openclaw --home --output openclaw.keela
keela check openclaw.keela
keela plan openclaw.keela --home
keela apply openclaw.keela --home
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove openclaw.keela --home
```

[Commands](../commands.md) says more about each.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Copy your setup first. Then take out what `keela plan` names, entry by entry, until nothing is in the way. Leave the
file where it is: it also has what the setup leaves out, such as `gateway`.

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
  openclaw { hidden_tools = ["delete_event"] }
}

pub setup home {
  targets = [openclaw]
  instructions = "Answer in one paragraph."
  model = "anthropic/claude-sonnet-5-5"
  mcp = [calendar]
  channels = [family]
  schedules = [morning]
  memory = true

  openclaw {
    gateway_mode = "local"
    tools_profile = "messaging"
    more_tools = ["read"]
    exec_mode = "ask"
  }
}
```

## Where Everything Goes

| In Keela | At home |
| --- | --- |
| `instructions` of a setup | A part of `~/.openclaw/workspace/AGENTS.md` |
| `model`, `memory`, `mcp`, `channels`, and options | `~/.openclaw/openclaw.json` |
| `skill` | `~/.openclaw/skills/NAME/` |
| `instructions` of a `schedule` | `~/.openclaw/workspace/schedules/NAME.md` |
| The time of a `schedule` | The database of OpenClaw, by a [command](#schedules) |

On Windows, `~` is `%USERPROFILE%`. If you moved the folder with `OPENCLAW_STATE_DIR` or a profile, say where it is with
[`keela folder add .openclaw PATH`](../commands.md#a-folder-somewhere-else). For a workspace that is somewhere else by itself, as with
`OPENCLAW_WORKSPACE_DIR` or a setting, it is `keela folder add .openclaw/workspace PATH`. In `AGENTS.md` and `openclaw.json`, Keela only changes its own part.

- **What it knows and remembers is its own.** Keela never reads, changes, or exports `USER.md`, `MEMORY.md`, `memory/`, or its database.
- **A running Gateway takes a change at once.** It skips one that it cannot read, and goes on with the settings from before. `openclaw config validate`
  says what is wrong.
- **Its Gateway does not start without `gateway.mode`.** `openclaw onboard` writes it. On a machine where you did not run that, the option
  `gateway_mode = "local"` does.
- **OpenClaw writes this file, too,** for instance with `openclaw config set`. That takes away the comments, and `keela plan` shows what else it
  changed as your change.
- **Keela only reads the file when each name is in double quotes.** OpenClaw takes more than that, such as `gateway: { mode: "local" }`. Then `keela plan` ends with an error, and
  any `openclaw config set` writes the whole file so that Keela can read it.

### Secrets

The file gets the value itself, and only you can read it. **The value of a secret should have nothing like `${NAME}` in it,** because OpenClaw would put a
variable in its place. For a plain text there is no such rule: Keela writes `$${NAME}`, and OpenClaw reads it as you wrote it.

## Who Can Write To It

By itself, OpenClaw gives a stranger who writes to it a code, and lets them in once somebody types it into `openclaw pairing approve`. With a channel of Keela, there are no codes.
Only those who are named get an answer:

| Platform | Its `token` | `people` | `groups` |
| --- | --- | --- | --- |
| `telegram` | The one of its bot | The number of a person | The number of a group, with its `-` |
| `discord` | The one of its bot | The number of a person | The number of a whole server |
| `whatsapp` | None | A phone number, as in `+391234567890` | The ID of a group, which ends with `@g.us` |

- **Everybody in a group of `groups` gets an answer,** also who joins it later. They have to name it, unless you write `mention = false`.
- **Without `people`, nobody can write to it alone.** Without `groups`, it answers in none.
- **Whoever was let in with a code before stays out,** unless `people` names them.
- **Several people do not see what another one wrote.** With more than one of them, Keela sets `dm_scope` to `per-channel-peer`. By itself, OpenClaw has one conversation for all of them, which
  `dm_scope = "main"` brings back.
- **A channel is one entry,** with everything that is in it. When you have one for the same platform already, it is in the way until you take it out.
- **Only `people` can give it a command,** such as `/new`, also in a group. Each of them can give every one that is not only for its owner. Keela writes them into `commands.allowFrom`, because OpenClaw also takes commands on Telegram from
  whomever that list names. An owner in your `commands.ownerAllowFrom` gets no answer there either, unless `people` names them.
- **On WhatsApp, you can also write to your own number** from the phone that it belongs to, without a name in `people`, as long as the channel has `people` at all.
- **No message changes who gets an answer,** because Keela turns `configWrites` off for a channel.
- **There is one bot for each platform.** Two channels for the same one are a mistake.
- **An ID that is none is refused,** such as `@ada`, or `accessGroup:friends`, which stands for a list that is somewhere else.

Two platforms need a plugin of OpenClaw first. Without it, nothing answers there:

```bash
openclaw plugins install @openclaw/discord
openclaw plugins install @openclaw/whatsapp
openclaw channels login --channel whatsapp
```

Slack is not there yet, because its bot needs two tokens. Signal is not there yet either, because it needs the phone number of the bot.

Also think about what a message could make it do. By itself, OpenClaw has all tools and runs every command without a question. The careful way is `tools_profile = "messaging"`,
with `more_tools` for what it needs beside that, and `denied_tools = ["exec"]`, so that it runs no command at all. [Its documentation](https://docs.openclaw.ai/tools/exec-approvals)
names this as the way to block them for good.

`exec_mode = "ask"` is weaker. What is on its list of allowed commands still runs without a question, and so do a few that only read, such as `head`. For everything else, somebody has to agree: on Telegram and Discord
an owner in `commands.ownerAllowFrom`, whom a setup cannot name. On WhatsApp, it can be the same person who wrote the message.

Take a `tools.allow` of your own out of the file before you use `more_tools`. OpenClaw refuses both together, and `allow` alone takes tools away: with `messaging` and only `read` in it,
nothing is left. To search in what it remembers, `messaging` needs `group:memory`, too.

## Schedules

OpenClaw keeps its times in a database, which only its own command changes, while the Gateway runs. Keela writes what to do into a file, and then shows you
the command for the rest:

```text
openclaw automations add --declaration-key keela:morning --name morning --cron "0 8 * * 1-5" --tz Europe/Rome --message "Do what schedules/morning.md says." --announce --channel telegram --to 12345678
```

- **Run it once,** and again when the time or the receiver changes. The same command never makes a second job. New `instructions` need no command.
  The top of the file says which time and receiver the setup has, so `keela plan` shows when one changed.
  `keela plan --commands` shows it again.
- **It needs the tool `read`** to open the file. With `tools_profile = "messaging"`, add it to `more_tools`. Otherwise, `keela plan` refuses the schedule.
- **When you take a schedule out of a setup,** its job stays, and finds no file. Keela then shows you `openclaw automations show morning`, which says its ID, and
  `openclaw automations rm ID` takes it away.
- **Without `timezone`,** the time is that of the machine. A job for each full hour, such as `0 * * * *`, can begin up to five minutes later, because OpenClaw spreads them.
- **Without `to`, nobody gets the answer.** `openclaw automations runs` shows it.
- **Its file is one that the agent can change,** as everything in its workspace. If a message made it do so, the next run would follow that. `keela plan` shows the change.
- **There are at most ten,** because each needs a command that you run.
- **On Discord, `to` has to be a person,** because a group there is a whole server and no room.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `model` | `agents.defaults.model`. It needs a provider, as in `anthropic/claude-sonnet-5-5` |
| `memory` | `plugins.slots.memory`: `memory-core`, or `none` |
| `url` of a server | `url` with the `transport` `streamable-http` |
| `run` of a server | `command` and `args` |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` also reports `agents`, `hooks`, and `tools` of a whole setup. In OpenClaw, an agent is one more assistant with a home of its own, and a hook is a program that it loads. For `tools`, use
the options.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one, such as a model without a provider,
a token for WhatsApp, or a schedule whose command would be longer than 300 characters.

## Options

These go into a block `openclaw { ... }` inside of the block that they are for.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `tools_profile` | `"minimal"`, `"coding"`, `"messaging"`, `"full"` | The tools that it begins with. Without it, all of them |
| `setup` | `more_tools` | `List<String>` | Tools that it has beside those of its profile, such as `read` or `group:web` |
| `setup` | `denied_tools` | `List<String>` | Tools that it never has, also when something else gives them to it |
| `setup` | `gateway_mode` | `"local"`, `"remote"` | Where its Gateway runs. It does not start without this, which `openclaw onboard` writes, too |
| `setup` | `workspace_only` | `Bool` | Whether its tools for files stay in its workspace. Without it, they reach every file of yours |
| `setup` | `exec_mode` | `"deny"`, `"allowlist"`, `"ask"`, `"auto"`, `"full"` | What happens with a command: nothing runs, only what is on a list, a person decides about the rest, a model does, or all of it runs. Without it, all of it |
| `setup` | `thinking` | `"off"`, `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"adaptive"`, `"max"`, `"ultra"` | How much a model thinks before it answers |
| `setup` | `timezone` | `String` | Where you are, so that it knows your time, such as `Europe/Rome` |
| `setup` | `dm_scope` | `"main"`, `"per-peer"`, `"per-channel-peer"`, `"per-account-channel-peer"` | Whether people who write to it alone share one conversation, `main`, or each have their own. With more than one person, without it, `per-channel-peer` |
| `skill` | `disable_model_invocation` | `Bool` | Whether only people can use it, with its command |
| `skill` | `user_invocable` | `Bool` | Whether it has a command for people |
| `mcp` | `enabled` | `Bool` | Whether OpenClaw uses it. Without it, yes |
| `mcp` | `tools` | `List<String>` | The only ones of its tools that a model gets, by their names there |
| `mcp` | `hidden_tools` | `List<String>` | Those of its tools that no model gets, by their names there |
| `mcp` | `timeout` | `Int` | How many milliseconds it has to answer |
| `mcp` | `connection_timeout` | `Int` | How many milliseconds it has until it is there |

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are `gateway` without its `mode`, `env`, `auth`, `models`, `commands`, and `plugins`.
- A channel that lets in people whom the file does not name: with codes, for everybody, or with a list from somewhere else. The same is so for one with
  several accounts, one that is off, one that holds back people or what they can do (such as `direct`, `dm`, `actions`, or a shorter list in `commands.allowFrom`), and
  one on another platform.
- A group in which only some people or rooms get an answer, and one with settings that a setup has nothing for.
- Other models to go on with when the first one does not answer.
- Servers that answer with `sse`, that take a variable outside of `env` and `headers`, or whose filter for tools is not what a setup has for it. `cwd` and `oauth` of a server.
- Schedules, because their times are in the database. An export only says that their files are there.
- `SOUL.md`, hooks, and skills in `~/.openclaw/workspace/skills/` and `~/.agents/skills/`.

## Sources

Everything here is from the documentation of OpenClaw: [configuration](https://docs.openclaw.ai/gateway/configuration),
[channels](https://docs.openclaw.ai/channels/groups), [automations](https://docs.openclaw.ai/automation/cron-jobs), [tools](https://docs.openclaw.ai/gateway/config-tools/tool-policy),
[MCP servers](https://docs.openclaw.ai/cli/mcp/transports), and [skills](https://docs.openclaw.ai/tools/skills). What it makes of a `$`, of a person with a code, and of a job with the same key was
looked up in the program itself, at version 2026.12.21.
