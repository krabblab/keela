# Claude Code

The plugin `keela-plugin-claude-code` sets up [Claude Code](https://code.claude.com/docs), for one project or for you. A setup names it as
`claude_code`.

## Get The Plugin

It comes with Keela:

```bash
keela target add claude_code
```

Keela shows its checksum, and asks whether you trust it. [Target Plugins](../plugins.md#install-a-plugin) says more.

## Install Claude Code

With a `version`, and with `--home`, the setup also [brings Claude Code](../commands.md#programs-that-a-setup-installs):

```keela
pub setup machine {
  targets = [claude_code]

  claude_code {
    version = "latest"
    permission_mode = "plan"
  }
}
```

- **It is the program of Anthropic,** from `downloads.claude.ai`, for Linux, macOS, and Windows, each on x86-64 and ARM. It takes about 350 MB of your disk.
- **You call it with `claude`,** and sign in yourself when it starts. Keela never sees your account.
- **It no longer updates itself.** Otherwise it would put another version in the place of the one that your setup names. For that, Keela writes
  [`DISABLE_UPDATES`](https://code.claude.com/docs/en/setup#disable-auto-updates) into the `env` of your settings, and `keela plan` shows it. `claude update` then says
  that updates are disabled by your administrator, and means this. Change the
  version in the setup, or apply again with `"latest"`.
- **This also holds for a Claude Code that you installed yourself.** When it has the right version, Keela leaves it as it is, and it stays at this version. For
  the next one, `keela plan` offers the one of Keela, and a script needs `--replace claude_code`.
- **With two setups that name a `version`,** the first one has the variable. When you remove that one, apply the other one again.
- **To keep its own updates,** write no `version`, and install Claude Code yourself. Or write `environment = { "DISABLE_UPDATES" = "0" }`, which Keela leaves as it is, and expect a warning after each update.

## Begin With What You Have

```bash
keela export claude_code
```

This writes `claude_code.keela` with the setup of the project that you are in. With `--home`, it is your own setup, and `plan`, `apply`,
and `remove` take `--home`, too. Read the file, change it, and then:

```bash
keela check claude_code.keela
keela plan claude_code.keela
keela apply claude_code.keela
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove claude_code.keela
```

[Commands](../commands.md) says more about each.

**An export turns every variable into a secret**, also a harmless one, because nobody can tell them apart. To write one back, put the
text where the secret is, for instance `"SHOP_STAGE" = "test"` instead of `"SHOP_STAGE" = secret("SHOP_STAGE")`. It then stands in the
source, and nobody needs to set it.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Commit or copy your setup first. Then:

1. Move `CLAUDE.md` and `.claude/CLAUDE.md` away. Their text is in the setup now, and Claude Code would read it twice. When a project
   also has an `AGENTS.md`, Claude Code reads that from then on.
2. Move away each whole file that `keela plan` says is in the way, most often those in `.claude/agents/` and `.claude/skills/`.
3. Where only an entry is in the way, take out that entry, as in `.claude/settings.json`, `.mcp.json`, or `~/.claude.json`. Leave
   these files where they are: they also have what the setup leaves out.

What `keela plan` leaves alone is there already. It works, and stays yours.

## An Example

```keela
skill release_notes {
  description = "Writes the notes for a release"
  instructions = "Read the log since the last tag, and write one line for each change that people notice."
}

mcp tickets {
  run = ["npx", "-y", "@example/tickets"]
  environment = { "TICKETS_TOKEN" = secret("TICKETS_TOKEN") }
}

hook tidy {
  on = after_tool
  tools = [edit]
  run = "make format"
}

agent reviewer {
  description = "Reviews a change before it is merged"
  instructions = "Look for mistakes first, and for style last."
  model = "opus"
  tools = [read, search]
  claude_code { max_turns = 30 }
}

pub setup shop {
  targets = [claude_code]
  instructions = "Run `make test` before you say that something works."
  skills = [release_notes]
  mcp = [tickets]
  hooks = [tidy]
  agents = [reviewer]
  allow { run = ["make test", "git diff"] }
  deny { read = [".env"] }

  claude_code {
    permission_mode = "acceptEdits"
    plugins = ["formatter@acme"]
    marketplaces = ["acme=acme/plugins"]
  }
}
```

## Where Everything Goes

| In Keela | In a project | At home, with `--home` |
| --- | --- | --- |
| `instructions` of a setup | `.claude/rules/NAME.md` | `~/.claude/rules/NAME.md` |
| `model`, permissions, hooks, and most options | `.claude/settings.json` | `~/.claude/settings.json` |
| Secrets in the option `environment` | `.claude/settings.local.json` | `~/.claude/settings.json` |
| `agent` | `.claude/agents/NAME.md` | `~/.claude/agents/NAME.md` |
| `skill` | `.claude/skills/NAME/` | `~/.claude/skills/NAME/` |
| `mcp` | `.mcp.json` | `~/.claude.json` |

On Windows, `~` is `%USERPROFILE%`. In the settings and the files with servers, Keela only changes its own entries. If you moved the
folder with `CLAUDE_CONFIG_DIR`, say where it is with [`keela folder add`](../commands.md#a-folder-somewhere-else), as in
`keela folder add .claude PATH`. Servers do not reach Claude Code then: it has its `.claude.json` in that folder, and Keela writes the one in your home.

- **Instructions get a file of their own** instead of a part of `CLAUDE.md`. Claude Code reads both in the same way, and a new `CLAUDE.md`
  would make it stop reading the `AGENTS.md` of a project.
- **Secrets stay out of what a project shares.** `.mcp.json` only gets `${TICKETS_TOKEN}`, and Claude Code puts the value there when it
  starts, so the variable has to be set then. `.claude/settings.local.json` gets real values, and Keela does not look
  whether Git ignores it. Before you apply such a setup in a Git repository, `git check-ignore .claude/settings.local.json` has to
  print that path. If it prints nothing, add the path to `.gitignore`.
- **`~/.claude.json` is also where Claude Code keeps its own state.** End its sessions before you apply a setup with servers to your home, so that
  none of them writes an older copy back.
- **Claude Code asks about the servers of a project** once more when it finds them, and about the project itself.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `run = ["git diff"]` in a permission | `Bash(git diff *)`, which is the command with whatever it gets. It is for `Bash`, and not for PowerShell |
| `connect = ["example.com"]` | `WebFetch(domain:example.com)`, for the tool that fetches pages. It does not hold back commands. A port cannot be there |
| `read` and `write` | Rules for `Read` and `Edit`. In `allow`, a path begins in the project, and at home in the folder that you work in, where it has to be a folder. In `confirm` and `deny`, a name alone counts in every folder |
| `tools = [search]` | `Glob` and `Grep`. `edit` is `Edit` and `Write`, `run` is `Bash`, `fetch` is `WebFetch`, and `web_search` is `WebSearch` |
| `skills`, `mcp`, and `agents` of an agent | Files and entries for all agents, because Claude Code has no private ones. With `tools`, the agent also gets the tools to use them |
| `hooks` of an agent | A part of its own file, for `before_tool`, `after_tool`, and `finish` |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` reports what Claude Code has nothing for: permissions of a single agent, and `tools` of a whole
setup. These are limits, so Keela leaves none of them out by itself. Take them out where you can go without. Some rules only show when the files are made, and `keela plan` says those:
an agent needs a `description`, a project cannot choose the mode `auto`, and a skill whose text runs a command needs the option `shell`, so
that you see it before you agree.

## Options

These go into a block `claude_code { ... }` inside of the block that they are for. Each has the name that Claude Code has for it, with `_`
between its words, unless a shorter one says more.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `allow_rules` | `List<String>` | What it does without a question, as rules of Claude Code |
| `setup` | `ask_rules` | `List<String>` | What it does once somebody agrees, as rules |
| `setup` | `deny_rules` | `List<String>` | What it never does, as rules of Claude Code |
| `setup` | `additional_directories` | `List<String>` | More folders to work in |
| `setup` | `plugins` | `List<String>` | Plugins to turn on, as in name@marketplace, or off with name@marketplace=off. Without @, it is one of claude-plugins-official |
| `setup` | `marketplaces` | `List<String>` | Where plugins come from, as in name=owner/repository, name=https://..., or name=./folder |
| `setup` | `environment` | names with a `String` or a secret | Variables for it and for everything that it starts |
| `setup` | `status_line` | `String` | A command that prints the line below the prompt |
| `setup` | `permission_mode` | `"default"`, `"acceptEdits"`, `"plan"`, `"auto"`, `"dontAsk"`, `"bypassPermissions"` | What it asks about when no rule says it. A project cannot choose auto or bypassPermissions |
| `setup` | `effort` | `"low"`, `"medium"`, `"high"`, `"xhigh"` | How long it thinks. At home, models since Opus 5.5 do not look at this |
| `setup` | `output_style` | `String` | The name of the style of its answers |
| `setup` | `language` | `String` | The language of its answers, such as japanese |
| `setup` | `main_agent` | `String` | The name of the agent that a conversation begins with |
| `setup` | `thinking` | `Bool` | Whether models think that can do without |
| `setup` | `auto_memory` | `Bool` | Whether it keeps notes for later |
| `setup` | `sandbox` | `Bool` | Whether commands run in a sandbox |
| `setup` | `cleanup_days` | `Int` | How many days it keeps conversations |
| `setup` | `commit_attribution` | `String` | What it adds to the message of a commit. An empty text adds nothing |
| `setup` | `pull_request_attribution` | `String` | What it adds to a pull request. An empty text adds nothing |
| `agent` | `other_tools` | `List<String>` | More of the only tools it has, by their names |
| `agent` | `disallowed_tools` | `List<String>` | The tools it never gets, by their names |
| `agent` | `permission_mode` | `"default"`, `"acceptEdits"`, `"plan"`, `"auto"`, `"dontAsk"`, `"bypassPermissions"` | What it asks about |
| `agent` | `max_turns` | `Int` | How many steps it can take |
| `agent` | `preload_skills` | `List<String>` | The names of skills that it has read from the start, instead of when it needs them |
| `agent` | `memory` | `"user"`, `"project"`, `"local"` | Where it keeps its notes |
| `agent` | `background` | `Bool` | Whether it always works in the background |
| `agent` | `omit_claude_md` | `Bool` | Whether it starts without any CLAUDE.md |
| `agent` | `effort` | `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"` | How long it thinks |
| `agent` | `isolation` | `"worktree"` | Whether it gets a copy of the files |
| `agent` | `color` | `"red"`, `"blue"`, `"green"`, `"yellow"`, `"purple"`, `"orange"`, `"pink"`, `"cyan"` | Its color in the list of tasks |
| `agent` | `initial_prompt` | `String` | The first message, when a conversation begins with this agent |
| `skill` | `when_to_use` | `String` | More about when to use it |
| `skill` | `argument_hint` | `String` | What to type behind its name, for people |
| `skill` | `arguments` | `List<String>` | The names of what is typed behind its name |
| `skill` | `disable_model_invocation` | `Bool` | Whether only a person can start it |
| `skill` | `user_invocable` | `Bool` | Whether a person can start it by its name |
| `skill` | `allowed_tools` | `List<String>` | What it does without a question while the skill is in use, as rules |
| `skill` | `disallowed_tools` | `List<String>` | What it never does while the skill is in use, as rules |
| `skill` | `model` | `String` | The model, when a person starts it by its name |
| `skill` | `effort` | `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"` | How long it thinks |
| `skill` | `context` | `"fork"` | Whether a subagent does it |
| `skill` | `agent` | `String` | The name of the subagent that does it |
| `skill` | `background` | `Bool` | Whether that subagent works in the background |
| `skill` | `paths` | `List<String>` | The files it is for, as patterns |
| `skill` | `shell` | `"bash"`, `"powershell"` | What runs the commands inside of its text, which happens as soon as it is read |
| `skill` | `license` | `String` | Its license |
| `skill` | `compatibility` | `String` | What it needs to work |
| `hook` | `matcher` | `String` | What else it runs for, by the names of tools, or a pattern for them or for another event |
| `hook` | `condition` | `String` | The rule that a tool has to match, as in `Bash(git *)` |
| `hook` | `async` | `Bool` | Whether nothing waits for it |
| `hook` | `status_message` | `String` | What people see while it runs |
| `hook` | `shell` | `"bash"`, `"powershell"` | What runs the command |
| `hook` | `on_failure` | `"continue"`, `"block"` | What happens to the work when it fails |

- **`allow_rules`, `ask_rules`, and `deny_rules`** take rules as Claude Code writes them, for what the shared fields cannot say, such as
  `"Bash(npm run build)"` for exactly one command.
- **`plugins`** turns a plugin on, or off with `"name@marketplace=off"`. Without `@`, it is one of `claude-plugins-official`.
- **`marketplaces`** says where plugins come from: `"acme=acme/plugins"` for GitHub, `"acme=https://..."` for another repository or
  for the address of a `marketplace.json`, and `"acme=./tools"` for a folder.

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- What is only for one person: `CLAUDE.local.md`, all of `.claude/settings.local.json` but its variables, and the servers in
  `~/.claude.json` for single projects.
- `AGENTS.md`, because other agents read it too, commands, output styles, scripts in `.claude/hooks/`, and rules with `paths`.
- Hooks for other events, and those that do not run a command. Servers of the types `sse` and `ws`, and those inside of an agent.
- Settings that no option has, each by its name. What can run, holds something back, sends work elsewhere,
  changes the instructions, or can have a secret comes first. Of all others, a file with more than 100 only gets their number.
- A server of an agent whose `tools` do not have `mcp__NAME__*`, since a setup would give the agent all tools of it.
- A skill with a `.claude-plugin` or a `.claude` folder inside. Claude Code loads plugins and more skills from there by itself, so a setup
  cannot write one either.
- A skill with a Git repository inside, which can name commands that Git runs.

## Sources

Everything here is from the documentation of Claude Code:
[settings](https://code.claude.com/docs/en/settings-reference), [permissions](https://code.claude.com/docs/en/permissions),
[memory](https://code.claude.com/docs/en/memory), [subagents](https://code.claude.com/docs/en/sub-agents),
[skills](https://code.claude.com/docs/en/skills), [hooks](https://code.claude.com/docs/en/hooks), and
[MCP](https://code.claude.com/docs/en/mcp).
