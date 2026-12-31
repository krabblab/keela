# Gemini CLI

The plugin `keela-plugin-gemini-cli` sets up [Gemini CLI](https://geminicli.com/docs), the coding agent of Google for the terminal, for one project or
for you. A setup names it as `gemini_cli`. It is made for the version 0.74.1.

## Get The Plugin

It comes with Keela:

```bash
keela target add gemini_cli
```

Keela shows its checksum, and asks whether you trust it. [Target Plugins](../plugins.md#install-a-plugin) says more.

## Install Gemini CLI, Too

With a `version` in the block of Gemini CLI, and with `--home`, Keela installs Gemini CLI itself, and moves it to another version when you change the number:

```keela
pub setup machine {
  targets = [gemini_cli]
  instructions = "Say what you did, and what is still open."

  gemini_cli { version = "latest" }
}
```

- **Node.js has to be there,** version 20 or newer. Gemini CLI is written for it, and Keela does not install it. Without it, `keela plan` says so.
- **It comes from [its releases](https://github.com/google-gemini/gemini-cli/releases)** on GitHub, as one file for all systems. Keela compares it with the SHA-256 that GitHub has for it.
  GitHub answers this question 60 times an hour for everybody at one address on the internet, so many computers behind one router may have to wait.
- **It stays at the version that you name.** By itself, Gemini CLI would call `npm` and install another one beside it, so Keela turns that off in your settings. The settings of a project
  can turn it on again there.
- **The plugin knows 0.74.0 and newer.**

[Commands](../commands.md#programs-that-a-setup-installs) says what happens to a Gemini CLI that is there already. Without `version`, Keela only sets it up.
[Its documentation](https://geminicli.com/docs/get-started/installation) has the other ways to install it.

## Begin With What You Have

```bash
keela export gemini_cli
```

This writes `gemini_cli.keela` with the setup of the project that you are in. With `--home`, it is your own setup, and `plan`, `apply`, and
`remove` take `--home`, too. Read the file, change it, and then:

```bash
keela check gemini_cli.keela
keela plan gemini_cli.keela
keela apply gemini_cli.keela
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove gemini_cli.keela
```

[Commands](../commands.md) says more about each.

**An export at home turns every variable and header into a secret**, also a harmless one, because nobody can tell them apart. To write one
back, put the text where the secret is, for instance `"SHOP_STAGE" = "test"` instead of `"SHOP_STAGE" = secret("SHOP_STAGE")`.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Commit or copy your setup first. Then:

1. Take the text out of `GEMINI.md`, or out of `~/.gemini/GEMINI.md`. It is in the setup now, and Gemini CLI would read it twice.
2. Take the hooks and the rules that the setup has out of `settings.json` and `~/.gemini/policies/`. Both would be there twice.
3. Move away each whole file that `keela plan` says is in the way, in `agents/` and `skills/`, and each agent whose file has another name
   than the agent itself.
4. Where only an entry is in the way, take out that entry. Leave the file where it is: it also has what the setup leaves out.
5. Plan again until nothing is in the way.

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
}

mcp docs {
  url = "https://docs.example.com/mcp"
  headers = { "Authorization" = "Bearer {secret("DOCS_TOKEN")}" }
}

hook check_changes {
  on = after_tool
  tools = [edit]
  run = "make check"
}

agent reviewer {
  description = "Reviews a change before it is merged"
  instructions = "Look for mistakes first, and for style last."
  tools = [read, search]
  mcp = [docs]
  gemini_cli { max_turns = 20 }
}

pub setup shop {
  targets = [gemini_cli]
  instructions = "Run `make test` before you say that something works."
  model = "gemini-2.5-pro"
  skills = [write_release_notes]
  mcp = [tickets, docs]
  hooks = [check_changes]
  agents = [reviewer]

  gemini_cli { disable_yolo_mode = "on" }
}
```

## Where Everything Goes

| In Keela | In a project | At home, with `--home` |
| --- | --- | --- |
| `instructions` of a setup | A part of `GEMINI.md` | A part of `~/.gemini/GEMINI.md` |
| `model`, options, `mcp`, and `hooks` | `.gemini/settings.json` | `~/.gemini/settings.json` |
| `allow`, `confirm`, and `deny` | Nothing, because Gemini CLI reads no rules of a project | `~/.gemini/policies/keela.toml` |
| `agent` | `.gemini/agents/NAME.md` | `~/.gemini/agents/NAME.md` |
| `skill` | `.gemini/skills/NAME/` | `~/.gemini/skills/NAME/` |

On Windows, `~` is `%USERPROFILE%`. If you moved the folder with the variable `GEMINI_CLI_HOME`, say where it is with [`keela folder add`](../commands.md#a-folder-somewhere-else),
as in `keela folder add .gemini PATH/.gemini`. In the settings and in `GEMINI.md`, Keela only changes its own part, and everything else stays as it is.

**Gemini CLI ignores most of a project until you trust its folder.** It asks when you start it there. Without a yes, it reads nothing
of what a setup writes there. The option `--skip-trust` of Gemini CLI starts it anyway, but without the settings. `keela plan`
does not know what you said. Each agent of a project also waits for your yes in Gemini CLI, and again after a change.

**Without a person to ask, it has fewer tools.** Started with `gemini -p`, it leaves out every tool that it would ask about, such as commands and
the tools of servers. Allow what a script needs, at home.

### Secrets

| Where | What the file gets |
| --- | --- |
| In a project | The name, as in `${TICKETS_TOKEN}`. The variable has to be there when Gemini CLI starts |
| At home | The value itself, in a file that only you can read |

Gemini CLI puts a variable in the place of `$NAME` and `${NAME}` in every text of its settings, and of `%NAME%` in the environment and the
headers of a server on Windows. Keela refuses these when a setup has them, because nobody would see that a variable goes somewhere. Write `secret("NAME")` for a server, and `keela plan` shows
who gets it. Only the command of a hook can have them, as in `"$GEMINI_PROJECT_DIR/scripts/check.sh"`.

**The value of a secret should have no `$` in it.** Gemini CLI looks for variables in the value, too, and changes it when it finds one.

## Permissions

They need `--home`. For a project, `keela plan` refuses them, because
[Gemini CLI does not read the rules of a project](https://geminicli.com/docs/reference/policy-engine), and nobody should count on a limit
that is not there.
For whole tools, `tools.exclude` in `.gemini/settings.json` works in a project that people trust. No option has it, so write it there yourself.

```keela
pub setup mine {
  targets = [gemini_cli]

  allow { run = ["git diff", "make test"] }
  confirm { run = ["git push"] }
  deny { run = ["sudo"] }

  gemini_cli { deny_tools = ["google_web_search"] }
}
```

Of the permissions, there is only `run`, and it is about commands. The rule with the highest priority counts, and Keela gives a limit more
than what is allowed: 980 for `deny`, 970 for `confirm`, and 300 for `allow`. So a limit also counts more than "always allow", which you can
answer to a question of Gemini CLI, and more than what the settings allow.

- **A command is for whatever comes after it.** `git push` is also for `git push --force`, and not for `git pushx`.
- **A limit compares the text of a command.** Gemini CLI looks at each part of `make test && git push` by itself, but `git -C . push` is
  another text than `git push`.
- **It asks about an allowed command that writes to a file** with `>`, or that has another one inside of `$( )`.
- **A limit for `run` does not hold back anything else.** Deny whole tools with `deny_tools`, or use the option `sandbox`.

`keela check` reports `read`, `write`, and `connect`. Gemini CLI has no rule that holds back a path or a host for sure: a search shows what is
in any file, and a page is fetched from an address somewhere in a text.

The options `allow_tools` and `deny_tools` are for whole tools, by
[the names of Gemini CLI](https://geminicli.com/docs/reference/tools), such as `web_fetch`. `mcp_docs_*` is every tool of the server `docs`.
There is none for asking about a whole tool, because Gemini CLI does not always do it: not in the mode `auto_edit`, and not for a server that
it trusts.

**What you allow also counts while it only plans,** with `approval_mode = "plan"`. An allowed command runs then, and an allowed `write_file`
changes files.

### Your Setup And The One Of A Project

The settings of a project count more than yours, one by one. So it can open what you closed, as with `sandbox`,
`approval_mode`, or `trust` for a server, and `keela plan` shows each that it would write. A file that came with
the project counts for its agent already, and the plan only says that it is there, so look into the setup, too. **A server of a project takes the place of yours with the same name,** as a whole: your `exclude_tools` for it are
gone, what you allowed for its tools counts for the other one, and a sign-in that Gemini CLI keeps for this name could go there. So look at the servers in `keela plan` before you
apply the setup of somebody else, and give your own ones names that no project has.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `model` | The name of a model, as in `gemini-2.5-pro` |
| `tools` of an agent | The only tools that it has. `read` is reading files and folders, `search` is searching, `edit` is changing files, `run` is commands, `fetch` is getting pages, and `web_search` is searching the web |
| `skills` and `mcp` of an agent | Files and entries for the whole conversation. With `tools`, the agent also gets the tool that loads a skill, and all tools of its servers |
| `tools` of a hook | A pattern for exactly these tools. More goes into the option `matcher` |
| `files` of a skill | Files beside it. None of them can be another `SKILL.md`, which Gemini CLI would not find |

A hook runs at one of these events:

| In Keela | In Gemini CLI |
| --- | --- |
| `start` | `SessionStart` |
| `prompt` | `BeforeAgent` |
| `before_tool` | `BeforeTool` |
| `after_tool` | `AfterTool` |
| `finish` | `AfterAgent` |
| `end` | `SessionEnd` |

What a hook prints has to be JSON, as [its documentation](https://geminicli.com/docs/hooks/reference) says. Gemini CLI shows other text to you as
a message.

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` reports what Gemini CLI has nothing for: `agents` of an agent, because one cannot start another, `tools` of a whole setup, and
permissions of a single agent. It leaves out `agents` and `allow`. `tools`, `confirm`, and `deny` are limits, so take them out yourself.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one:

- An agent needs a `description`, and a name with small letters only. `generalist`, `codebase_investigator`, `cli_help`, and `browser_agent`
  are those of Gemini CLI.
- The instructions of an agent have no `${NAME}`, for which Gemini CLI would look for a value. `$NAME` stays as it is.
- The instructions of a setup take in no other file than one that ends in `.md`, because `@.env` would send your keys to the model. Between
  backticks, `@` is only a letter. Gemini CLI looks for them in the whole `GEMINI.md`, so close each one in your own text above, too.
- A server has no `_` in its name, because the rules of Gemini CLI read it only up to there. Write `mcp "my-server"`.
- A server cannot get variables such as `NODE_OPTIONS` or `LD_PRELOAD`. Gemini CLI would leave them out without a word.
- A setup with `instructions` and `context_files` needs `GEMINI.md` in that list.

## Options

These go into a block `gemini_cli { ... }` inside of the block that they are for. Most have the name that Gemini CLI has for them.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `context_files` | `List<String>` | The files with instructions that it reads in each folder and in ~/.gemini, all with .md at the end. Without it, only GEMINI.md |
| `setup` | `allow_tools` | `List<String>` | Tools that it uses without a question. Only with --home |
| `setup` | `deny_tools` | `List<String>` | Tools that it never uses. Only with --home |
| `setup` | `approval_mode` | `"plan"`, `"default"`, `"auto_edit"` | Whether it only plans, asks before each change, or changes files at once |
| `setup` | `checkpointing` | `"off"`, `"on"` | Whether it keeps a copy before it changes a file, for `/restore` |
| `setup` | `enable_notifications` | `Bool` | Whether the terminal tells you when it waits or is done |
| `setup` | `max_session_turns` | `Int` | How many turns a conversation keeps. Without it, all |
| `setup` | `include_directories` | `List<String>` | More folders that it works in |
| `setup` | `respect_git_ignore` | `"off"`, `"on"` | Whether it skips what Git ignores, often files with keys |
| `setup` | `respect_gemini_ignore` | `"off"`, `"on"` | Whether it skips what `.geminiignore` names |
| `setup` | `sandbox` | `"docker"`, `"podman"`, `"sandbox-exec"`, `"runsc"`, `"lxc"`, `"windows-native"` | What it runs in, so that it reaches less of the computer. The network stays open |
| `setup` | `tool_sandboxing` | `"off"`, `"on"` | Whether each tool runs in a sandbox of its own |
| `setup` | `disable_yolo_mode` | `"off"`, `"on"` | Whether nobody can start it without any questions |
| `setup` | `disable_always_allow` | `"off"`, `"on"` | Whether nobody can answer a question for good |
| `setup` | `redact_environment` | `"off"`, `"on"` | Whether commands get no variables that can hold a secret |
| `setup` | `shell_timeout` | `Int` | How many seconds a command can stay silent. Without it, 300 |
| `setup` | `usage_statistics` | `"off"`, `"on"` | Whether Google hears how it is used |
| `agent` | `display_name` | `String` | What people see as its name |
| `agent` | `max_turns` | `Int` | After how many turns it stops. Without it, 30 |
| `agent` | `timeout_mins` | `Int` | After how many minutes it stops. Without it, 10 |
| `agent` | `other_tools` | `List<String>` | More tools that it has beside `tools`, by the names of Gemini CLI, such as `mcp_docs_*` |
| `hook` | `name` | `String` | What people see as its name, and turn it off by |
| `hook` | `description` | `String` | What it is for, in the list of hooks |
| `hook` | `matcher` | `String` | What else it runs for: a pattern for the names of tools, or how a session starts or ends |
| `hook` | `sequential` | `Bool` | Whether the hooks of its event wait for each other |
| `mcp` | `timeout` | `Int` | How many milliseconds it has to answer. Without it, 600000 |
| `mcp` | `trust` | `Bool` | Whether nobody is asked about its tools |
| `mcp` | `include_tools` | `List<String>` | The only tools of it that Gemini CLI uses |
| `mcp` | `exclude_tools` | `List<String>` | The tools of it that Gemini CLI never uses |

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are `tools.core`, `tools.allowed`, `tools.exclude`, and `security.auth`.
- Rules that say more than a tool or a command, such as `argsPattern` or `modes`, and rules of a project, which do nothing. All rules stay
  when a setup cannot have one of the limits, when the settings hold back tools (such as `tools.exclude`), or when one that
  allows something has the same priority as a limit, or a higher one. Otherwise, the setup would allow more than you did.
- Agents that run somewhere else, and `temperature` and `mcp_servers` of an agent. In its file, Gemini CLI would not fill in a secret.
- Servers with a `_` in the name, of the type `sse`, or with a variable that has another value when it is not there, as in `${NAME:-value}`.
- `cwd`, `oauth`, and other ways to sign in to a server.
- Hooks for events that Keela has no word for, such as `BeforeModel`.
- Commands in `.gemini/commands/`, scripts in `.gemini/hooks/`, and skills in `.agents/skills/`, which other agents read, too.
- A skill with another skill inside, with a folder that an agent loads by itself, such as `.gemini`, or with a Git repository, which can
  name commands that Git runs.

`GEMINI.md` can take in other files with `@path`. The text comes along, and the other files do not. An export says so. With a file that
does not end in `.md`, the text stays, too.

It says nothing about extensions, about what an administrator set for the whole computer, or about a `GEMINI.md` in a folder below. It never looks at how
you sign in, or at your conversations.

## Sources

Everything here is from the documentation of Gemini CLI: [settings](https://geminicli.com/docs/reference/configuration),
[instructions](https://geminicli.com/docs/cli/gemini-md), [rules](https://geminicli.com/docs/reference/policy-engine),
[tools](https://geminicli.com/docs/reference/tools), [agents](https://geminicli.com/docs/core/subagents),
[skills](https://geminicli.com/docs/cli/creating-skills), [hooks](https://geminicli.com/docs/hooks/reference), and
[MCP servers](https://geminicli.com/docs/tools/mcp-server). The priorities of what you answer, the names that it refuses, and how it
fills in variables are from [its source](https://github.com/google-gemini/gemini-cli), at version 0.74.1.
