# Claude Code

The plugin `keela-claude-code` sets up [Claude Code](https://code.claude.com/docs), for one project or for you. A setup names it as
`claude_code`.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-claude-code
keela target add target/release/keela-claude-code
```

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
folder with `CLAUDE_CONFIG_DIR`, `--home` does not find it: a plugin never sees that variable.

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

`keela check` reports what Claude Code has nothing for: `budget`, `timeout`, and permissions of a single agent, and `tools` of a whole
setup. Use `optional(...)` for `budget` and `timeout` where a setup is fine without them. Limits cannot be optional, so take out `tools` and
permissions. Some rules only show when the files are made, and `keela plan` says those:
an agent needs a `description`, a project cannot choose the mode `auto`, and a skill whose text runs a command needs the option `shell`, so
that you see it before you agree.

## Giving It Work

A program with `ask = ["claude_code"]` in its `allow` can [give work to Claude Code](../language/permissions.md#agents). Keela starts `claude --print` for
each `ask`, which needs version 2.1.248 or later, a login that is already there, and your account pays for it.

| In the `agent` | What Claude Code gets |
| --- | --- |
| `instructions` | More of its system prompt, in a file |
| `tools` | The only tools that it has. Without the field: `Read`, `Grep`, and `Glob`, with `Edit` and `Write` for `write`, `Bash` for `run`, and `WebFetch` for `connect` |
| `allow` | Rules for what it does without a question. Everything else that would need one is refused |
| `deny` | Rules for what it never does |
| `budget` | `--max-budget-usd`. Claude Code estimates what it has spent, and can go over it a little |
| `disallowed_tools`, `max_turns`, and `effort` in `claude_code` | The flags of the same name |

`keela check` refuses `confirm`, since nobody is there to answer, and the options `other_tools`, `permission_mode`, and `isolation`, which only a subagent has.

- **It starts with `--restricted`,** so nothing from your settings or those of the project counts: no rules, hooks, plugins, servers, skills, or notes. What an
  organization has set for the computer still does, and `CLAUDE.md` can still be read. A login from `apiKeyHelper`, or from `env` in your settings, is not found either. Use `claude auth login`
  or one of the variables below.
- **Its tools for files stay in the folder of the program** and in the folders of `read` and `write`, which have to be there. A path to somewhere else is written as a whole, without `~` or `..`.
- **`run` gives it the shell,** where Claude Code also lets it run commands that only read, such as `ls` and `cat`, without a rule. `deny.read` holds
  its tools and the commands that it understands, and not a script that opens a file itself.
- **`connect` does not hold back every page.** Where it names a host, Claude Code also fetches from
  [a set of documentation domains](https://code.claude.com/docs/en/tools-reference#webfetch-tool-behavior) that it knows, without a rule. Name one of them in `deny.connect` to close it. Without
  `connect`, the agent does not get the tool, also when `tools` has `fetch`.
- **Commands do not inherit the key of its login.** Keela sets `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB`, which takes what looks like one out of
  [their environment](https://code.claude.com/docs/en/env-vars#what-the-subprocess-environment-scrub-removes). Before version 2.1.251 it took out `ANTHROPIC_API_KEY` and not the others below. On macOS and Windows,
  a command that `run` allows can still look for one in other processes of yours.
- **`disallowed_tools` takes only the names of tools here.** A rule for a path, a command, or a host goes into `deny`.
- **`tools = [web_search]` finds nothing,** because a search needs a rule that `allow` has no field for.
- **Brackets in `allow` and `deny` are refused,** as they would end a rule.
- **For an answer with a type,** it gets the schema with `--json-schema`, and Keela checks the answer again.
- **It keeps no conversation** of such work.

For its login it may get `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_BASE_URL`, `CLAUDE_CODE_OAUTH_TOKEN`, and `CLAUDE_CONFIG_DIR`, when they are set.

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
[skills](https://code.claude.com/docs/en/skills), [hooks](https://code.claude.com/docs/en/hooks),
[MCP](https://code.claude.com/docs/en/mcp), [runs without a person](https://code.claude.com/docs/en/headless), and
[flags](https://code.claude.com/docs/en/cli-reference).
