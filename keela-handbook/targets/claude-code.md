# Claude Code

The plugin `keela-claude-code` sets up [Claude Code](https://code.claude.com/docs), for one project or for you. A setup names it as
`claude_code`.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-claude-code
keela target add target/release/keela-claude-code
```

Then `keela export claude_code` writes what a project has as Keela source, and `--home` does the same for your own setup.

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
  starts, so the variable has to be set then. `.claude/settings.local.json` gets real values. Keep it out of Git.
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

`keela check` reports what Claude Code has nothing for: `budget`, `timeout`, and permissions of a single agent, and `tools` of a whole
setup. Use `optional(...)` where a setup is fine without it. Some rules only show when the files are made, and `keela plan` says those:
an agent needs a `description`, a project cannot choose the mode `auto`, and a skill whose text runs a command needs the option `shell`, so
that you see it before you agree.

## Options

These go into a block `claude_code { ... }`. `keela explain claude_code` lists them with a line about each.

| In | Options |
| --- | --- |
| `setup` | `permission_mode`, `allow_rules`, `ask_rules`, `deny_rules`, `additional_directories`, `environment`, `plugins`, `marketplaces`, `effort`, `output_style`, `language`, `main_agent`, `thinking`, `auto_memory`, `sandbox`, `status_line`, `cleanup_days`, `commit_attribution`, `pull_request_attribution` |
| `agent` | `other_tools`, `disallowed_tools`, `permission_mode`, `max_turns`, `preload_skills`, `memory`, `background`, `omit_claude_md`, `effort`, `isolation`, `color`, `initial_prompt` |
| `skill` | `when_to_use`, `argument_hint`, `arguments`, `disable_model_invocation`, `user_invocable`, `allowed_tools`, `disallowed_tools`, `model`, `effort`, `context`, `agent`, `background`, `paths`, `shell`, `license`, `compatibility` |
| `hook` | `matcher`, `condition`, `async`, `status_message`, `shell`, `on_failure` |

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
- Settings that no option has, each by its name.

The text of `CLAUDE.md` becomes the `instructions` of the setup. So where the export came from, applying it gives Claude Code the same text
twice. Take one of them away there.

## Sources

Everything here is from the documentation of Claude Code:
[settings](https://code.claude.com/docs/en/settings-reference), [permissions](https://code.claude.com/docs/en/permissions),
[memory](https://code.claude.com/docs/en/memory), [subagents](https://code.claude.com/docs/en/sub-agents),
[skills](https://code.claude.com/docs/en/skills), [hooks](https://code.claude.com/docs/en/hooks), and
[MCP](https://code.claude.com/docs/en/mcp).
