# Pi

The plugin `keela-plugin-pi` sets up [Pi](https://docs.earendil.com/pi/latest), a small coding agent for the terminal, for one project or for you. A setup names it as
`pi`. It is made for the version 1.12.0.

**Pi asks nobody before it does something.** It reads, changes, and runs whatever you could, and has no permissions that a setup could
have. Read [Without Permissions](#without-permissions) before you give a setup to others.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-plugin-pi
keela target add target/release/keela-plugin-pi
```

## Install Pi, Too

With a `version` in the block of Pi, and with `--home`, Keela installs Pi itself, and moves it to another version when you change the number:

```keela
skill write_release_notes {
  description = "Writes the notes for a release"
  instructions = "Read the log since the last tag, and write one line for each change that people notice."
}

pub setup machine {
  targets = [pi]
  model = "anthropic/claude-sonnet-5-5"
  skills = [write_release_notes]

  pi {
    version = "latest"
    tools = ["read", "grep", "find", "ls"]
    project_trust = "never"
  }
}
```

- **It is the program from [the releases of Pi](https://github.com/earendil-works/pi/releases)** on GitHub, for Linux, macOS, and Windows, each on
  x86-64 and ARM. It takes about 135 MB of your disk, and needs no Node.js. There is none for a Linux with musl, such as Alpine.
- **You call it with `pi`,** and give it your providers yourself, with `/login`. Keela never sees your keys.
- **Change the version in the setup, and not with `pi update`,** or Keela puts the one of the setup back. The oldest one is 1.3.0.

## Begin With What You Have

```bash
keela export pi
```

This writes `pi.keela` with the setup of the project that you are in. With `--home`, it is your own setup, and `plan`, `apply`, and `remove`
take `--home`, too. Read the file, change it, and then:

```bash
keela check pi.keela
keela plan pi.keela
keela apply pi.keela
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove pi.keela
```

[Commands](../commands.md) says more about each.

**An export at home turns every variable and header into a secret**, also a harmless one, because nobody can tell them apart. To write one
back, put the text where the secret is, for instance `"SHOP_STAGE" = "test"` instead of `"SHOP_STAGE" = secret("SHOP_STAGE")`.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Commit or copy your setup first. Then:

1. Take the text out of `AGENTS.md`, or out of `~/.pi/agent/AGENTS.md`. It is in the setup now, and Pi would read it twice. When it came from
   a `CLAUDE.md`, you can leave that one: Pi does not read it beside an `AGENTS.md`.
2. Move away each whole skill that `keela plan` says is in the way.
3. Where only an entry is in the way, take out that entry. Leave the file where it is: it also has what the setup leaves out.
4. Plan again until nothing is in the way.

What `keela plan` leaves alone is there already. It works, and stays yours.

## An Example

```keela
skill write_release_notes {
  description = "Writes the notes for a release"
  instructions = "Read the log since the last tag, and write one line for each change that people notice."
}

mcp tickets {
  run = ["npx", "-y", "@example/tickets"]
  environment = { "TICKETS_TOKEN" = secret("TICKETS_TOKEN") }
  pi { hidden_tools = ["delete_*"] }
}

mcp docs {
  url = "https://docs.example.com/mcp"
  headers = { "Authorization" = "Bearer {secret("DOCS_TOKEN")}" }
  pi { description = "Search and read the documentation of the shop" }
}

pub setup shop {
  targets = [pi]
  instructions = "Run `make test` before you say that something works."
  model = "anthropic/claude-sonnet-5-5"
  skills = [write_release_notes]
  mcp = [tickets, docs]

  pi {
    thinking_level = "high"
    tools = ["-bash"]
  }
}
```

## Where Everything Goes

| In Keela | In a project | At home, with `--home` |
| --- | --- | --- |
| `instructions` of a setup | A part of `AGENTS.md` | A part of `~/.pi/agent/AGENTS.md` |
| `model` and options | `.pi/settings.json` | `~/.pi/agent/settings.json` |
| `mcp` | `.pi/mcp.json` | `~/.pi/agent/mcp.json` |
| `skill` | `.pi/skills/NAME/` | `~/.pi/agent/skills/NAME/` |

On Windows, `~` is `%USERPROFILE%`. If you moved the folder with `PI_CODING_AGENT_DIR`, say where it is with [`keela folder add`](../commands.md#a-folder-somewhere-else),
as in `keela folder add .pi/agent PATH`. In `AGENTS.md` and both `.json` files, Keela only changes its own part. Everything else stays as it is.

- **Pi reads one file with instructions in each folder:** `AGENTS.override.md`, or else `AGENTS.md`, or else `CLAUDE.md`. The last two can end
  with `.MD`, too. So a new `AGENTS.md`
  hides a `CLAUDE.md` beside it. Move its text to `AGENTS.md`, or into the setup. `keela plan` warns you about an `AGENTS.override.md`.
- **Other agents read `AGENTS.md`, too.** With several of them in `targets`, one can find the same text twice.
- **A project counts only after you trust it.** Pi asks once, and until then, it takes nothing from `.pi/` but the folder for conversations. `pi -p` cannot ask, and leaves it out
  without a word. Start it with `--approve`, or say yes with `/trust`. Pi always reads `AGENTS.md`, also without trust.
- **A server or a skill of a project takes the place of yours with the same name.** For a server, that is everything that yours has, such as
  tools that you hide. So look at both in `keela plan` before you apply a setup of somebody else.
- **The model of a project counts more than yours,** and with it its provider, which gets the conversation. `keela plan` only names the
  setting, so look into the setup.
- **Pi changes these files, too.** When you save another model with `/model`, or turn off a server with `/mcp`, `keela plan` shows it as your
  change, and keeps it until you decide.

### Secrets

| Where | What the file gets |
| --- | --- |
| In a project | The name, as in `${TICKETS_TOKEN}`. The variable has to be there when Pi starts, or the server does not |
| At home | The value itself, in a file that only you can read |

**The value of a secret should have no `$` in it, and no `!` at its beginning.** Pi looks into the value, too: it puts a variable in the place
of `$NAME`, and runs what comes after a `!` at the beginning as a command. In a project, it only looks at the name, and any value works.

For a plain text, there is no such rule: Keela writes `$$` for `$`, and Pi reads it as you wrote it.

## Without Permissions

`keela check` reports `allow`, `confirm`, and `deny` for Pi, because it has nothing for them. Its [documentation](https://docs.earendil.com/pi/latest/security)
says the same: what keeps Pi away from something is only what it cannot reach. What a setup can do instead:

- **Give it fewer tools.** At home, `tools = ["read", "grep", "find", "ls"]` lets it read, and not change or run anything. In a project, take some
  away instead, as in `["-bash", "-edit", "-write"]`, because a whole list there gives back what somebody took away for themselves. This is what Pi begins with: people can turn a tool on again while they work.
- **For no tools at all,** write `tools = []` at home. In a project, that only takes away the usual ones, and not what people added for
  themselves. Keela writes it as `["-read", "-bash", "-edit", "-write"]`. An empty `defaultTools` that you
  write yourself does not hold: when a project takes one tool away, Pi begins with its usual ones again.
- **Hide tools of a server** with `hidden_tools`, or all but some with `exposure = "hidden"` and `direct_tools`.
- **Run it in a container** or as another user of the computer. [Pi says how](https://docs.earendil.com/pi/latest/containerization).

With a server, Pi also gives the model `codemode`, for small programs that it writes. These only reach the tools that it has, and no files or
commands by themselves.

A server runs beside Pi with your permissions, whatever `tools` says.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `model` | `defaultProvider` and `defaultModel`. It needs both, as in `anthropic/claude-sonnet-5-5` or `openrouter/anthropic/claude-sonnet-5.5` |
| `run` of a server | `command` and `args`. Pi runs no shell for it, and reads `~/` at the beginning of a word as your home |
| `files` of a skill | Files beside it. Pi finds no skill inside of another one, so none of them can be a `SKILL.md` |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` also reports `agents`, `hooks`, and `tools` of a whole setup. Pi has these only from an extension, which is a program that it
loads. For `tools`, use the option.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one:

- A model needs its provider.
- Two servers cannot be called `my-notes` and `my_notes`, because Pi takes them for one.
- `direct_tools` and `hidden_tools` cannot have the same tool, or both a name with `*`. Then nobody could say which of them counts.
- A `-` in `tools` needs a tool that Pi has itself, because with a wrong name, nothing would go away.

## Options

These go into a block `pi { ... }` inside of the block that they are for. Most have the name that Pi has for them, in small letters.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `tools` | `List<String>` | The tools that it begins with, such as `read`, or a change to them, such as `-bash` |
| `setup` | `thinking_level` | `"off"`, `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"` | How much a model thinks before it answers. Without it, medium |
| `setup` | `enabled_models` | `List<String>` | The models that people can switch between, as in `anthropic/*` |
| `setup` | `theme` | `String` | The name of its colors |
| `setup` | `hide_thinking` | `Bool` | Whether it leaves out what a model thinks from what people see |
| `setup` | `compaction` | `Bool` | Whether it sums up a long conversation before there is no room left |
| `setup` | `codemode` | `"on"`, `"only"` | Whether the model has its tools beside the programs that it writes, or only in them |
| `setup` | `max_retries` | `Int` | How often it tries again when a provider does not answer. Without it, 3 |
| `setup` | `skill_commands` | `Bool` | Whether the list of commands has one for each skill |
| `setup` | `cache_warming` | `"off"`, `"streaming"`, `"idle"` | When it pays a little to keep a long conversation cheap. Without it, also between two questions. Only with --home |
| `setup` | `block_images` | `"off"`, `"on"` | Whether no picture goes to a model |
| `setup` | `extra_usage_warning` | `"off"`, `"on"` | Whether it says when a subscription with Anthropic could cost more |
| `setup` | `analytics` | `"off"`, `"on"` | Whether the makers of Pi hear how it is used |
| `setup` | `project_trust` | `"ask"`, `"never"`, `"always"` | What happens with the setup of a project that nobody decided about. Only with --home |
| `setup` | `share_destination` | `"auto"`, `"gist"`, `"radius"` | Where a conversation goes when somebody shares it |
| `setup` | `session_folder` | `String` | The folder for conversations |
| `skill` | `disable_model_invocation` | `Bool` | Whether only people can use it, with its command |
| `mcp` | `enabled` | `Bool` | Whether Pi uses it. Without it, yes |
| `mcp` | `description` | `String` | What it offers, in one sentence for the model |
| `mcp` | `timeout` | `Int` | How many seconds it has to answer. Without it, 60 |
| `mcp` | `exposure` | `"codemode"`, `"deferred"`, `"direct"`, `"hidden"` | How the model gets its tools: from programs that it writes, when it looks for them, at once, or not at all |
| `mcp` | `direct_tools` | `List<String>` | The tools of it that the model gets at once, whatever `exposure` says, as in `search` or `get_*` |
| `mcp` | `hidden_tools` | `List<String>` | The tools of it that nobody can use, as in `delete` or `delete_*` |

A setup of a project counts more than what people have for themselves. So it can make Pi less careful with them than they chose, as with
`tools`, `block_images`, or `session_folder`. `keela plan` shows each option that it would write. A file that came with
the project counts for its agent already, and the plan only says that it is there, so look into the setup, too.

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are `packages`, `extensions`, `shellPath`, and `httpProxy`.
- A file that is no plain JSON. Pi takes no comments, and reads nothing of a file with one.
- `oauth`, `auth`, and `cwd` of a server. A server with `auth` comes along, and cannot sign in without it.
- Two servers that Pi takes for one, such as `my-notes` and `my_notes`, and each server with a part that is not what a setup has for it.
- Servers with a command for a value, as in `!gh auth token`, with a variable whose name has small letters, or of the type `sse`, and those with
  other words than `direct` and `hidden` for a single tool.
- What a project changes in a server of yours, such as `"enabled": false` without an address.
- Extensions, prompts, themes, `SYSTEM.md`, and `APPEND_SYSTEM.md`.
- Skills in `.agents/skills/`, those without a folder of their own, and those in a group of several. What a `.gitignore` beside them names comes
  along, although Pi skips it.
- A skill with another skill inside, with a folder that an agent loads by itself, such as `.pi`, or with a Git repository, which can name
  commands that Git runs.

It never looks at `~/.pi/agent/models.json` and `~/.pi/agent/auth.json`, because both can hold your keys. When your model comes from
`models.json`, share that file on its own, without them. It also says nothing about instructions in the folders above the project, although Pi
reads them, and nothing about packages that you installed.

## Sources

Everything here is from the documentation of Pi: [configuration](https://docs.earendil.com/pi/latest/configuration),
[settings](https://docs.earendil.com/pi/latest/settings), [MCP servers](https://docs.earendil.com/pi/latest/mcp), [skills](https://docs.earendil.com/pi/latest/skills), and
[security](https://docs.earendil.com/pi/latest/security). Which file with instructions it reads, and what it makes of a value of a server are from
[its source](https://github.com/earendil-works/pi), at version 1.12.0.
