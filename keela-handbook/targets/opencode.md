# OpenCode

The plugin `keela-plugin-opencode` sets up [OpenCode](https://opencode.ai/docs), an open source coding agent for many models, for one project or
for you. A setup names it as `opencode`. It is made for OpenCode 2, from version 2.4.0 on. OpenCode 1 reads other files.

## Get The Plugin

It comes with Keela:

```bash
keela target add opencode
```

Keela shows its checksum, and asks whether you trust it. [Target Plugins](../plugins.md#install-a-plugin) says more.

## Install OpenCode

With a `version`, and with `--home`, the setup also [brings OpenCode](../commands.md#programs-that-a-setup-installs):

```keela
pub setup machine {
  targets = [opencode]

  opencode {
    version = "latest"
    share = "disabled"
  }
}
```

- **It is the program from the releases of OpenCode** on GitHub, for Linux, macOS, and Windows, each on x86-64 and ARM. It takes about 265 MB
  of your disk. On x86-64, it is the build that runs on every such processor.
- **You call it with `opencode`,** and give it your providers yourself, with `opencode auth`. Keela never sees your keys.
- **Change the version in the setup, and not in OpenCode.** Keela writes `update: "disable"`, so that OpenCode does not take the version away
  that the setup names.

## Begin With What You Have

```bash
keela export opencode
```

This writes `opencode.keela` with the setup of the project that you are in. With `--home`, it is your own setup, and `plan`, `apply`, and
`remove` take `--home`, too. Read the file, change it, and then:

```bash
keela check opencode.keela
keela plan opencode.keela
keela apply opencode.keela
```

They find mistakes, show what would change, and change it. To take the setup away again:

```bash
keela remove opencode.keela
```

[Commands](../commands.md) says more about each.

**An export at home turns every variable and header into a secret**, also a harmless one, because nobody can tell them apart. To write one
back, put the text where the secret is, for instance `"SHOP_STAGE" = "test"` instead of `"SHOP_STAGE" = secret("SHOP_STAGE")`.

**In the place that it came from**, the setup finds its own files. Keela overwrites nothing that it did not write, so `keela apply` ends
with things in the way. Commit or copy your setup first. Then:

1. Take the text out of `AGENTS.md`, or out of `~/.config/opencode/AGENTS.md`. It is in the setup now, and OpenCode would read it twice.
2. Take what the setup has out of an `opencode.json` in the folder of the project, and out of each `opencode.jsonc`. OpenCode reads all of
   them, and [the last one counts](#several-configurations).
3. Move away each whole file that `keela plan` says is in the way, in `agents/`, `skills/`, and `instructions/`.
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

agent reviewer {
  description = "Reviews a change before it is merged"
  instructions = "Look for mistakes first, and for style last."
  tools = [read, search]
  mcp = [docs]
  opencode { steps = 30 }
}

pub setup shop {
  targets = [opencode]
  instructions = "Run `make test` before you say that something works."
  model = "anthropic/claude-sonnet-5-5"
  skills = [write_release_notes]
  mcp = [tickets, docs]
  agents = [reviewer]

  allow {
    read = ["."]
    run = ["git diff", "make test"]
  }

  confirm { run = ["git push"] }
  deny { read = [".env"] }

  opencode {
    otherwise = "ask"
    share = "disabled"
  }
}
```

## Where Everything Goes

| In Keela | In a project | At home, with `--home` |
| --- | --- | --- |
| `instructions` of a setup | `.opencode/instructions/SETUP.md`, which the configuration names | `~/.config/opencode/instructions/SETUP.md`, in the same way |
| `model`, options, permissions, and `mcp` | `.opencode/opencode.json` | `~/.config/opencode/opencode.json` |
| `agent` | `.opencode/agents/NAME.md` | `~/.config/opencode/agents/NAME.md` |
| `skill` | `.opencode/skills/NAME/` | `~/.config/opencode/skills/NAME/` |

On Windows, `~` is `%USERPROFILE%`. If you moved the folder with a variable such as `XDG_CONFIG_HOME`,
say where it is with [`keela folder add`](../commands.md#a-folder-somewhere-else), as in
`keela folder add .config/opencode PATH`. In `opencode.json`, Keela only changes its own entries, and everything else stays as it is.

The instructions have a file of their own, because a new `AGENTS.md` would make OpenCode stop reading a `CLAUDE.md` beside it, and because
other agents read it, too.

### Several Configurations

OpenCode adds up every configuration that it finds: `opencode.json` and `opencode.jsonc` in the folder of the project, and then the two in
`.opencode/`. The later one counts more, and its permissions come after those of the others. **So an `.opencode/opencode.jsonc` of yours
can take back what a setup says**, also a limit. `keela plan` does not see that. Keep only one of the two.

### Secrets

| Where | What the file gets |
| --- | --- |
| In a project | The name, as in `{env:TICKETS_TOKEN}`. The variable has to be there when OpenCode starts |
| At home | The value itself, in a file that only you can read |

OpenCode replaces `{env:NAME}` and `{file:PATH}` in every text of its configuration. Keela refuses both when a setup has them, because nobody
would see that a file or a variable goes somewhere. Write `secret("NAME")` for a server, and `keela plan` shows who gets it.

## Permissions

**OpenCode allows everything that no rule is about**, apart from a few things such as reading a `.env`. So `allow` alone holds nothing
back. With `otherwise = "ask"` or `otherwise = "deny"`, it does.

The last rule that fits counts. Keela writes the rules of all setups as one list: `otherwise`, then the option `rules`, and then what is
allowed, what is confirmed, and what is denied.

| In Keela | The rules in OpenCode |
| --- | --- |
| `run = ["git push"]` | `shell` for `git push` and whatever comes after it |
| `read = ["docs"]` | `read` for `docs` and everything in it. `.` is the whole project, with every `.env` |
| `write = ["docs"]` | `edit` for the same |
| `read = [".env"]` in a limit | The same, and for a `.env` in every folder, because the name stands alone |
| `connect = ["example.com"]` | `webfetch`. An `allow` is for `https` only, and a limit for everything at this host |

These rules hold back less than they seem to:

- **A limit for `read` does not hold back a search or a command.** `grep` finds what is in a file, and `cat` shows it. Deny those as well,
  with `rules = ["deny grep *"]` and a limit for `run`, or use a sandbox.
- **A limit for `run` compares the text of a command.** OpenCode looks at each part of `make test && git push` by itself, but `git -C . push`
  is another text than `git push`.
- **A command that is allowed can write files,** also where `write` is denied: `echo text > file` counts as `echo`.
- **A limit for a whole path does not count inside of the project.** There, OpenCode compares paths from the project on. So
  `read = ["~/shop/keys"]` holds nothing back when somebody starts OpenCode in `~/shop`. Name `keys` as well.
- **A limit for `connect` is only for its tool that gets pages,** not for commands and servers. It compares the address as the model writes it.
  When an allowed host leads to another one, OpenCode follows without a question, unless that one is denied.
- **The rules count for the agents `plan` and `explore`, too,** and come after their own. So with an `allow` for
  `write`, both can change files, which OpenCode denies them without a setup, and with `otherwise = "ask"`, they can ask for it.

An `allow` for a path outside of the project has to be a folder. For a single file there, OpenCode also needs a rule for the folder that it is
in, as in `rules = ["allow external_directory ~/lists/*"]`.

With `otherwise = "deny"`, servers, skills, and agents need a rule, too, as in `rules = ["allow docs_* *"]` for the server `docs`. A limit in
the option `rules` is weaker than one in `deny`: what any setup allows or confirms comes after it, and so do the `rules` of a later setup.
Among the setups, limits in `deny` come last. Only the `rules` of an agent and [other files](#several-configurations) count more.

`*` and `?` stand for other letters in a rule, and Keela refuses them in these fields. The option `rules` takes them.

### An Agent With `tools`

It can do nothing but what its `tools` say: `read` is reading files, `search` is searching, `edit` is changing files, `run` is
commands, `fetch` is getting pages, and `web_search` is searching the web. Its own `skills`, `mcp`, and `agents` come on top. The limits of the setups that Keela writes in the same place stay, unless its own
`rules` say something else, and nothing that a setup allows gives it another tool. **Limits from other files end for its tools:** for OpenCode, the rules of an agent count more than those of
every configuration. So a limit of your own, in `~/.config/opencode/`, does not hold for an agent of a project that has `run` in its `tools`.

## What Each Field Means

| Field | Becomes |
| --- | --- |
| `model` | A provider and a name, as in `anthropic/claude-sonnet-5-5`. For an agent, it can end with a variant, as in `#high` |
| `skills` and `mcp` of an agent | Files and entries for the whole conversation. Only `tools` keep an agent to its own |
| `files` of a skill | Files beside it. OpenCode finds no skill inside of another one, so none of them can be a `SKILL.md` |
| An agent called `build`, `plan`, `general`, or `explore` | A change to the one that comes with OpenCode. It keeps its `mode` when the setup has none |

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` reports what OpenCode has nothing for: `hooks`, `tools` of a whole setup, and permissions of a single agent. It leaves out
`hooks` and `allow`. `tools`, `confirm`, and `deny` are limits, so take them out yourself. For an agent,
use the option `rules`. OpenCode runs something at an event only from a plugin of its own, which is a program.

Some rules only show when the files are made. `keela check` does not know them, and only `keela plan` refuses what breaks one: a model needs
its provider, a server cannot be called `external`, `generate`, or `opencode`, and an agent with a server `shop` needs `shop_admin` as well, when
the setup has both, because a rule only has the beginning of the name.

## Options

These go into a block `opencode { ... }` inside of the block that they are for. Most have the name that OpenCode has for them.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `otherwise` | `"ask"`, `"deny"` | What happens with everything that no rule is about. Without it, OpenCode allows it |
| `setup` | `rules` | `List<String>` | Rules as OpenCode has them, as in "ask shell git push *". The last one that fits counts, and what the setup allows, confirms, and denies comes after them |
| `setup` | `default_agent` | `String` | The name of the agent that a conversation begins with |
| `setup` | `share` | `"manual"`, `"auto"`, `"disabled"` | Whether conversations can get a public address: when somebody asks for it, always, or never |
| `setup` | `snapshots` | `Bool` | Whether it keeps copies of the files, to undo what it did |
| `setup` | `automations` | `Bool` | Whether it can work at set times, without anybody there |
| `agent` | `mode` | `"primary"`, `"all"`, `"subagent"` | Whether people talk to it, other agents start it, or both. Without it, other agents start it |
| `agent` | `rules` | `List<String>` | Rules that are only for this agent, as in "deny edit *". They come after all others |
| `agent` | `steps` | `Int` | How many steps it can take |
| `agent` | `hidden` | `Bool` | Whether the lists for people leave it out |
| `agent` | `color` | `String` | Its color, as in #ff8800 |
| `skill` | `disable_model_invocation` | `Bool` | Whether it is left out of what the model can choose from |
| `mcp` | `disabled` | `Bool` | Whether it is only there, and not in use |
| `mcp` | `codemode` | `Bool` | Whether the model reaches its tools from programs that it writes, instead of one by one |

With `share = "auto"` in a project, every conversation of everyone who works there gets a public address.

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- Settings that no option has, each by its name. Among them are `provider`, `policies`, `formatter`, `lsp`, and `plugins`. What can run, sends
  work elsewhere, or can have a secret comes first.
- All `permissions` of a file when one rule cannot be in a setup, because the others mean something else without it. An agent with such a
  rule is left out as a whole: it could do more without it.
- What is in the form of OpenCode 1: `tools` and `permission` of an agent, servers right in `mcp`, and the folders `agent/` and `mode/`.
- Files and addresses in `instructions` that are somewhere else.
- `cwd`, `oauth`, and timeouts of a server.
- Commands, plugins, and tools in the folder of OpenCode. The last two are programs.
- A skill with another skill inside, with a folder that an agent loads by itself, such as `.opencode`, or with a Git repository, which can
  name commands that Git runs.
- `update`, which Keela writes itself when a setup has a `version`.

It reads the folder of the project and `.opencode/` in it, and says nothing about those in a folder below, or about skills in `.claude/skills/` and
`.agents/skills/`, although OpenCode finds them. It also says nothing about a `CLAUDE.md`, which OpenCode reads where no `AGENTS.md` is. It never looks at your keys and conversations in `~/.local/share/opencode/`.

## Sources

Everything here is from the documentation of OpenCode 2:
[configuration](https://opencode.ai/docs/config), [permissions](https://opencode.ai/docs/permissions),
[instructions](https://opencode.ai/docs/instructions), [agents](https://opencode.ai/docs/agents),
[skills](https://opencode.ai/docs/skills), and [MCP servers](https://opencode.ai/docs/mcp-servers). In which order it reads its files, how it
compares a rule, and what its own agents can do are from [its source](https://github.com/anomalyco/opencode), at version 2.6.7.
