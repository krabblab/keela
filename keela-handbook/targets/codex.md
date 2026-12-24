# Codex

The plugin `keela-codex` sets up [Codex](https://learn.chatgpt.com/docs), the coding agent of OpenAI, for one project or for you. A
setup names it as `codex`.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-codex
keela target add target/release/keela-codex
```

## Begin With What You Have

```bash
keela export codex
```

This writes `codex.keela` with the setup of the project that you are in. With `--home`, it is your own setup, and `plan`, `apply`, and
`remove` take `--home`, too. Read the file, change it, and then:

```bash
keela check codex.keela
keela plan codex.keela
keela apply codex.keela
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove codex.keela
```

[Commands](../commands.md) says more about each.

**An export turns every variable and header into a secret**, also a harmless one, because nobody can tell them apart. To write one back,
put the text where the secret is, for instance `"SHOP_STAGE" = "test"` instead of `"SHOP_STAGE" = secret("SHOP_STAGE")`.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Commit or copy your setup first. Then:

1. Take the text out of `AGENTS.md`, or out of `~/.codex/AGENTS.md`. It is in the setup now, and Codex would read it twice. Move an
   `AGENTS.override.md` away as a whole, because Codex reads nothing else as long as it is there.
2. Take the hooks out of `config.toml` and `hooks.json`. Codex would run them twice.
3. Move away each whole file that `keela plan` says is in the way, in `.codex/agents/` and `.agents/skills/`.
4. Set each variable that the export named, where Codex starts. Your copy has the values. Then, where only an entry is in the way, take
   out that entry. Leave the file where it is: it also has what the setup leaves out.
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
  codex { startup_timeout_sec = 20 }
}

mcp docs {
  url = "https://docs.example.com/mcp"
  headers = { "Authorization" = "Bearer {secret("DOCS_TOKEN")}" }
}

hook tidy {
  on = after_tool
  tools = [edit]
  run = "make format"
}

agent reviewer {
  description = "Reviews a change before it is merged"
  instructions = "Look for mistakes first, and for style last."
  codex { model_reasoning_effort = "high" }
}

pub setup shop {
  targets = [codex]
  instructions = "Run `make test` before you say that something works."
  skills = [write_release_notes]
  mcp = [tickets, docs]
  hooks = [tidy]
  agents = [reviewer]

  codex {
    approval_policy = "on-request"
    sandbox_mode = "workspace-write"
    web_search = "cached"
  }
}
```

### A Profile

A setup with the option `profile` becomes a [profile](https://learn.chatgpt.com/docs/config-file/config-advanced#profiles), which counts
only for those who start `codex --profile deep_review`. Codex has them at home only:

```keela
pub setup deep_review {
  targets = [codex]
  instructions = "Review like an owner, and change nothing."

  codex {
    profile = "deep_review"
    model_reasoning_effort = "high"
    sandbox_mode = "read-only"
  }
}
```

## Where Everything Goes

| In Keela | In a project | At home, with `--home` | With a `profile` |
| --- | --- | --- | --- |
| `instructions` of a setup | A part of `AGENTS.md` | A part of `~/.codex/AGENTS.md` | `developer_instructions` in the file of the profile |
| `model`, options, `mcp`, and `hooks` | `.codex/config.toml` | `~/.codex/config.toml` | `~/.codex/PROFILE.config.toml` |
| `agent` | `.codex/agents/NAME.toml` | `~/.codex/agents/NAME.toml` | The same as at home, for every profile |
| `skill` | `.agents/skills/NAME/` | `~/.agents/skills/NAME/` | The same as at home, for every profile |

On Windows, `~` is `%USERPROFILE%`. If you moved the folder with `CODEX_HOME`, `--home` does not find it: a plugin never sees that variable.
In `AGENTS.md` and in each `config.toml`, Keela only changes its own part. Comments, order, and everything else stay as they are.

- **Codex reads `.codex/` and the instructions of a project only once you trust it.** Keela never does that for you. Codex also asks about
  each new hook before it runs, in `/hooks`.
- **`AGENTS.md` counts in every folder of the project, until Codex has read enough.** That is 32768 bytes for all of these files together. Keela
  refuses instructions that are longer alone. With `project_doc_max_bytes` in the setup, that number counts instead.
- **An `AGENTS.override.md` hides the `AGENTS.md` beside it**, with the part of Keela, and `keela plan` warns you about it. A new
  `AGENTS.md` hides the files that `project_doc_fallback_filenames` names in the same folder.
- **Other agents read `AGENTS.md` and `.agents/skills/`, too.** With several of them in `targets`, one can find the same text twice.

### Secrets

Codex takes a secret by the name of its variable, so Keela writes only the name wherever it can, also at home. The variable has to be there
when Codex starts.

| In the setup | In the file |
| --- | --- |
| `environment = { "TOKEN" = secret("TOKEN") }` | `env_vars = ["TOKEN"]` |
| `headers = { "Authorization" = "Bearer {secret("TOKEN")}" }` | `bearer_token_env_var = "TOKEN"` |
| `headers = { "X-Key" = secret("KEY") }` | `env_http_headers = { "X-Key" = "KEY" }` |
| Anything else, such as another name for the variable | At home, the value itself. In a project, Keela refuses it and says what to write instead |

### Approvals And The Sandbox

Codex takes these settings from a project that somebody trusts. So a setup for a project could take the questions and the sandbox away
from everyone who works there, and Keela refuses it:

- `approval_policy = "never"` and `approvals_reviewer = "auto_review"`
- `sandbox_mode = "danger-full-access"`, `network_access`, and `writable_roots`
- `default_tools_approval_mode = "approve"` of a server

With `--home` you choose them for yourself, and `keela plan` shows each. An export of a project names them and leaves them where they are.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `tools = [edit]` of a hook | The matcher `apply_patch`, which is how Codex changes files. `run` is `Bash`. It reads and searches with commands, and no hook sees a search of the web |
| `skills` and `mcp` of an agent | Files and entries for the whole conversation, because an agent has what the conversation has that starts it |
| `files` of a skill | Files beside it. Codex finds a `SKILL.md` in any folder below, so a skill cannot have another one inside |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` reports what Codex has nothing for: `tools`, `hooks`, `agents`, `budget`, `timeout`, and permissions of a single agent, and
`tools` and permissions of a whole setup. Use `optional(...)` for `hooks`, `agents`, `budget`, and `timeout` where a setup is fine without
them. Limits cannot be optional, so take out `tools` and permissions. `allow`, `confirm`, and `deny` have no
counterpart, because Codex decides with its sandbox. Its [rules](https://learn.chatgpt.com/docs/agent-configuration/rules) for commands are
something else: what they allow runs outside of the sandbox.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one: a project
cannot have [some settings](#approvals-and-the-sandbox) and [some secrets](#secrets), an agent needs a `description` and `instructions`,
a hook on `end` has three seconds, and one on `prompt` or `finish` cannot have a `matcher`.

## Giving It Work

A program with `ask = ["codex"]` in its `allow` can [give work to Codex](../language/permissions.md#agents). Keela starts `codex exec` for each `ask`,
which needs version 0.138.0 or later, a login that is already there, and your account pays for it.

| In the `agent` | What Codex gets |
| --- | --- |
| `instructions` | The beginning of its input, before the prompt |
| `allow.read` and `allow.write` | Paths of a permission profile that is only for this work. Without them, commands read the folder of the program and change nothing |
| `allow.connect` | Hosts that commands reach through the proxy of Codex. Without it, they reach none |
| `deny.read` and `deny.connect` | Paths and hosts that stay closed. A name alone counts in every folder |
| `model_reasoning_effort` in `codex` | The setting of the same name |

- **It works with a shell in a sandbox,** and that is its only tool. So it can always run commands, and they can do no more than the profile says. That is
  why `keela check` refuses `run` in `allow` and `deny`, `write` in `deny`, and `tools`. It refuses `confirm`, since nobody is there to answer.
- **`budget` is not held,** because Codex counts tokens and no money. Use `optional(...)`, and a `timeout`.
- **Your `config.toml` and rules do not count,** and neither do hooks, plugins, servers, apps, and web search. What an organization has set for the computer
  still does, and can change what is held. `AGENTS.md` is read as always.
- **`.git`, `.codex`, `.agents`, and `.aws` stay as they are** right in each folder that it may write, unless `write` names them.
- **Codex looks for denied names when a command starts.** What is made after that can be read by the same command.
- **A pattern can only be a name in `deny`,** as in `*.env`.
- **For an answer with a type,** it gets the schema with `--output-schema` when every field is needed. Otherwise the schema stands in its input, because the
  service refuses it. Keela checks the answer in both cases.
- **Permission profiles are a beta of Codex** and can change. The hosts need its proxy, which is an experiment.

For its login it may get `CODEX_API_KEY`, `CODEX_ACCESS_TOKEN`, `CODEX_HOME`, `CODEX_CA_CERTIFICATE`, and `OPENAI_IDENTITY_TOKEN_FILE`, when they are set.
Its commands do not get variables with `KEY`, `SECRET`, or `TOKEN` in their names.

## Options

These go into a block `codex { ... }` inside of the block that they are for. Each has the name that Codex has for it, without the table that it is
in.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `profile` | `String` | The profile that has the instructions, the settings, the servers, and the hooks, for `codex --profile`. Only with --home |
| `setup` | `approval_policy` | `"on-request"`, `"never"` | When it asks before it does something. A project cannot choose never |
| `setup` | `approvals_reviewer` | `"user"`, `"auto_review"` | Who answers when it asks. A project cannot choose auto_review |
| `setup` | `sandbox_mode` | `"read-only"`, `"workspace-write"`, `"danger-full-access"` | What commands can reach. A project cannot choose danger-full-access |
| `setup` | `network_access` | `Bool` | Whether commands reach the network with workspace-write. Only with --home |
| `setup` | `writable_roots` | `List<String>` | More folders that commands can change with workspace-write, as whole paths. Only with --home |
| `setup` | `exclude_slash_tmp` | `Bool` | Whether commands cannot change /tmp with workspace-write |
| `setup` | `exclude_tmpdir_env_var` | `Bool` | Whether commands cannot change the folder in TMPDIR with workspace-write |
| `setup` | `allow_login_shell` | `Bool` | Whether commands can run in a login shell |
| `setup` | `web_search` | `"disabled"`, `"cached"`, `"indexed"`, `"live"` | Whether it searches the web, and where |
| `setup` | `model_reasoning_effort` | `String` | How long it thinks, such as low, medium, or high. The model says which it has |
| `setup` | `plan_mode_reasoning_effort` | `String` | How long it thinks while it makes a plan |
| `setup` | `model_reasoning_summary` | `"auto"`, `"concise"`, `"detailed"`, `"none"` | How much it tells about what it thinks |
| `setup` | `model_verbosity` | `"low"`, `"medium"`, `"high"` | How long its answers are |
| `setup` | `review_model` | `String` | The model for `/review` |
| `setup` | `service_tier` | `String` | How fast it is served, such as fast |
| `setup` | `project_doc_max_bytes` | `Int` | How many bytes it reads of the instructions of a project. Without it, 32768 |
| `setup` | `project_doc_fallback_filenames` | `List<String>` | Files with instructions where a folder has no AGENTS.md |
| `setup` | `file_opener` | `"vscode"`, `"vscode-insiders"`, `"windsurf"`, `"cursor"`, `"none"` | What opens the files that it names |
| `agent` | `model_reasoning_effort` | `String` | How long it thinks, such as low, medium, or high. The model says which it has |
| `agent` | `model_reasoning_summary` | `"auto"`, `"concise"`, `"detailed"`, `"none"` | How much it tells about what it thinks |
| `agent` | `model_verbosity` | `"low"`, `"medium"`, `"high"` | How long its answers are |
| `skill` | `allow_implicit_invocation` | `Bool` | Whether it uses the skill by itself, and not only when somebody names it |
| `hook` | `matcher` | `String` | What else it runs for, by the names of tools, or a pattern for them or for how a session starts |
| `hook` | `async` | `Bool` | Whether nothing waits for it |
| `hook` | `status_message` | `String` | What people see while it runs |
| `mcp` | `enabled` | `Bool` | Whether Codex uses it |
| `mcp` | `required` | `Bool` | Whether Codex does not start without it |
| `mcp` | `startup_timeout_sec` | `Int` | How many seconds it has to start |
| `mcp` | `tool_timeout_sec` | `Int` | How many seconds each of its tools has |
| `mcp` | `enabled_tools` | `List<String>` | The only tools of it that Codex uses |
| `mcp` | `disabled_tools` | `List<String>` | The tools of it that Codex never uses |
| `mcp` | `default_tools_approval_mode` | `"prompt"`, `"auto"`, `"writes"`, `"approve"` | When Codex asks before it uses its tools. A project cannot choose approve |

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are trust in folders, permission profiles, providers of models, `notify`, and an
  `approval_policy` with `granular`. What can run, holds something back, sends work
  elsewhere, changes the instructions, or can have a secret comes first. Of all others, a file with more than 100 only gets their number.
- What a project cannot choose, as [above](#approvals-and-the-sandbox), and what Codex does not read in a project.
- `[profiles.NAME]` and `profile` in `config.toml`, which Codex no longer reads.
- Hooks for other events, those that do not run a command, and those with `commandWindows` or another field that a setup has nothing for.
- A server with rules for single `tools`, and an agent with `features` or `skills`. These can hold it back, and it could do more without them.
- The files in `.codex/rules/`, and scripts in `.codex/hooks/`.
- Skills in `.codex/skills/`, where Codex still finds them. Move each to `.agents/skills/`, and export again.
- A skill with another skill inside, with a folder that an agent loads by itself, such as `.codex`, or with a Git repository, which can name
  commands that Git runs.

It reads the folder of the project, and says nothing about an `AGENTS.md`, a `.codex/`, or an `.agents/skills/` in a folder below, although Codex
reads those when you work there.

## Sources

Everything here is from the documentation of Codex:
[configuration](https://learn.chatgpt.com/docs/config-file/config-reference),
[profiles and projects](https://learn.chatgpt.com/docs/config-file/config-advanced),
[instructions](https://learn.chatgpt.com/docs/agent-configuration/agents-md),
[approvals and the sandbox](https://learn.chatgpt.com/docs/agent-approvals-security),
[MCP](https://learn.chatgpt.com/docs/extend/mcp), [hooks](https://learn.chatgpt.com/docs/hooks),
[subagents](https://learn.chatgpt.com/docs/agent-configuration/subagents),
[runs without a person](https://learn.chatgpt.com/docs/non-interactive-mode), [permission profiles](https://learn.chatgpt.com/docs/permissions), and
[skills](https://learn.chatgpt.com/docs/build-skills). Which files Codex skips when they are empty, how it reads a matcher, and where it looks for
skills are from [its source](https://github.com/openai/codex).
