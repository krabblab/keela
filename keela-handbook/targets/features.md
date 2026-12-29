# What Each Target Has

<!-- `make record` makes this page from what the plugins say about themselves. Do not change it by hand. -->

What a [setup](../language/setups.md) can say, and which agent has something for it:

- **Yes**: the target has it.
- **In part**: it has some of it, and the words below the table say what.
- **No**: it has nothing for it, and `keela check` says so before anything changes.

**Yes means that something arrives, not that it works the same.** The `skills`, `mcp`, and `agents` of an agent can reach the whole
conversation. A `model` is passed on as it stands, so choose one that each target has.

**Before you move a setup, look at its blocks for one target.** Another target does not read them. `keela check` names those that hold limits,
and not the others, such as a model or a color.

**No does not mean that a target has no limits.** Codex has `sandbox_mode`, and Krabb has `preset`, each in its own block. Krabb keeps
its instructions in its own home, where `krabb hatch` changes them.

A few rules only show in `keela plan`, such as what a project cannot choose for everyone who works there. The page of each target
has them, and how it does what stands here.

## Targets

- [Claude Code](claude-code.md) is `claude_code` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Codex](codex.md) is `codex` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Gemini CLI](gemini-cli.md) is `gemini_cli` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Hermes](hermes.md) is `hermes` in a setup. Its plugin has the version 0.1.0, and works only at home.
- [Krabb](krabb.md) is `krabb` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [OpenClaw](openclaw.md) is `openclaw` in a setup. Its plugin has the version 0.1.0, and works only at home.
- [OpenCode](opencode.md) is `opencode` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Pi](pi.md) is `pi` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.

## Agents

The fields of [`agent`](../language/setups.md#agents).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `description` | Yes | Yes | Yes | No | No | No | Yes | No |
| `instructions` | Yes | Yes | Yes | No | Yes | No | Yes | No |
| `model` | Yes | Yes | Yes | No | Yes | No | Yes | No |
| `tools` | Yes | No | Yes | No | No | No | Yes | No |
| `skills` | Yes | Yes | Yes | No | No | No | Yes | No |
| `mcp` | Yes | Yes | Yes | No | No | No | Yes | No |
| `hooks` | Yes | No | No | No | No | No | No | No |
| `agents` | Yes | No | No | No | No | No | Yes | No |
| `allow` | No | No | No | No | No | No | No | No |
| `confirm` | No | No | No | No | No | No | No | No |
| `deny` | No | No | No | No | No | No | No | No |

The same in words:

- Claude Code has nothing for `allow`, `confirm`, and `deny`.
- Codex has nothing for `tools`, `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- Gemini CLI has nothing for `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- Hermes has nothing for any of it.
- Krabb has nothing for `description`, `tools`, `skills`, `mcp`, `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- OpenClaw has nothing for any of it.
- OpenCode has nothing for `hooks`, `allow`, `confirm`, and `deny`.
- Pi has nothing for any of it.

## Setups

The fields of [`setup`](../language/setups.md#setups).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `instructions` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `model` | Yes | Yes | Yes | In part | Yes | In part | Yes | Yes |
| `tools` | No | No | No | No | No | No | No | No |
| `skills` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `mcp` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `hooks` | Yes | Yes | Yes | No | No | No | No | No |
| `agents` | Yes | Yes | Yes | No | Yes | No | Yes | No |
| `channels` | No | No | No | In part | In part | In part | No | No |
| `schedules` | No | No | No | In part | No | In part | No | No |
| `memory` | No | No | No | In part | No | In part | No | No |
| `allow` | Yes | No | In part | No | No | No | Yes | No |
| `confirm` | Yes | No | In part | No | No | No | Yes | No |
| `deny` | Yes | No | In part | No | No | No | Yes | No |

The same in words:

- Claude Code has nothing for `tools`, `channels`, `schedules`, and `memory`.
- Codex has nothing for `tools`, `channels`, `schedules`, `memory`, `allow`, `confirm`, and `deny`.
- Gemini CLI has nothing for `tools`, `channels`, `schedules`, and `memory`. Of `allow`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`. Of `confirm`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`. Of `deny`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`.
- Hermes has nothing for `tools`, `hooks`, `agents`, `allow`, `confirm`, and `deny`. Of `instructions`, it has all only at home. Of `model`, it has all only at home. Of `skills`, it has all only at home. Of `mcp`, it has all only at home. Of `channels`, it has all only at home. Of `schedules`, it has all only at home. Of `memory`, it has all only at home.
- Krabb has nothing for `instructions`, `tools`, `skills`, `mcp`, `hooks`, `schedules`, `memory`, `allow`, `confirm`, and `deny`. Of `channels`, it has all only at home.
- OpenClaw has nothing for `tools`, `hooks`, `agents`, `allow`, `confirm`, and `deny`. Of `instructions`, it has all only at home. Of `model`, it has all only at home. Of `skills`, it has all only at home. Of `mcp`, it has all only at home. Of `channels`, it has all only at home. Of `schedules`, it has all only at home. Of `memory`, it has all only at home.
- OpenCode has nothing for `tools`, `hooks`, `channels`, `schedules`, and `memory`.
- Pi has nothing for `tools`, `hooks`, `agents`, `channels`, `schedules`, `memory`, `allow`, `confirm`, and `deny`.

## Skills

The fields of [`skill`](../language/setups.md#skills).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `description` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `instructions` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `files` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |

The same in words:

- Claude Code has all of it.
- Codex has all of it.
- Gemini CLI has all of it.
- Hermes has something for all of it. Of `description`, it has all only at home. Of `instructions`, it has all only at home. Of `files`, it has all only at home.
- Krabb has nothing for any of it.
- OpenClaw has something for all of it. Of `description`, it has all only at home. Of `instructions`, it has all only at home. Of `files`, it has all only at home.
- OpenCode has all of it.
- Pi has all of it.

## Hooks

The fields of [`hook`](../language/setups.md#hooks).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `on` | Yes | Yes | Yes | No | No | No | No | No |
| `run` | Yes | Yes | Yes | No | No | No | No | No |
| `tools` | Yes | In part | Yes | No | No | No | No | No |
| `timeout` | Yes | Yes | Yes | No | No | No | No | No |

The same in words:

- Claude Code has all of it.
- Codex has something for all of it. Of `tools`, it has `edit` and `run`, and nothing for `read`, `search`, `fetch`, and `web_search`.
- Gemini CLI has all of it.
- Hermes has nothing for any of it.
- Krabb has nothing for any of it.
- OpenClaw has nothing for any of it.
- OpenCode has nothing for any of it.
- Pi has nothing for any of it.

## MCP Servers

The fields of [`mcp`](../language/setups.md#mcp-servers).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `run` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `environment` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `url` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |
| `headers` | Yes | Yes | Yes | In part | No | In part | Yes | Yes |

The same in words:

- Claude Code has all of it.
- Codex has all of it.
- Gemini CLI has all of it.
- Hermes has something for all of it. Of `run`, it has all only at home. Of `environment`, it has all only at home. Of `url`, it has all only at home. Of `headers`, it has all only at home.
- Krabb has nothing for any of it.
- OpenClaw has something for all of it. Of `run`, it has all only at home. Of `environment`, it has all only at home. Of `url`, it has all only at home. Of `headers`, it has all only at home.
- OpenCode has all of it.
- Pi has all of it.

## Channels

The fields of [`channel`](../language/setups.md#channels).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `platform` | No | No | No | In part | In part | In part | No | No |
| `token` | No | No | No | In part | No | In part | No | No |
| `people` | No | No | No | In part | In part | In part | No | No |
| `groups` | No | No | No | In part | No | In part | No | No |
| `mention` | No | No | No | In part | No | In part | No | No |

The same in words:

- Claude Code has nothing for any of it.
- Codex has nothing for any of it.
- Gemini CLI has nothing for any of it.
- Hermes has something for all of it. Of `platform`, only at home, it has `telegram`, `discord`, and `whatsapp`. Of `token`, it has all only at home. Of `people`, it has all only at home. Of `groups`, it has all only at home. Of `mention`, it has all only at home.
- Krabb has nothing for `token`, `groups`, and `mention`. Of `platform`, only at home, it has `telegram`, `discord`, `slack`, `signal`, and `whatsapp`. Of `people`, it has all only at home.
- OpenClaw has something for all of it. Of `platform`, only at home, it has `telegram`, `discord`, and `whatsapp`. Of `token`, it has all only at home. Of `people`, it has all only at home. Of `groups`, it has all only at home. Of `mention`, it has all only at home.
- OpenCode has nothing for any of it.
- Pi has nothing for any of it.

## Schedules

The fields of [`schedule`](../language/setups.md#schedules).

| Field | Claude Code | Codex | Gemini CLI | Hermes | Krabb | OpenClaw | OpenCode | Pi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `cron` | No | No | No | In part | No | In part | No | No |
| `instructions` | No | No | No | In part | No | In part | No | No |
| `timezone` | No | No | No | In part | No | In part | No | No |
| `channels` | No | No | No | In part | No | In part | No | No |
| `to` | No | No | No | In part | No | In part | No | No |

The same in words:

- Claude Code has nothing for any of it.
- Codex has nothing for any of it.
- Gemini CLI has nothing for any of it.
- Hermes has something for all of it. Of `cron`, it has all only at home. Of `instructions`, it has all only at home. Of `timezone`, it has all only at home. Of `channels`, it has all only at home. Of `to`, it has all only at home.
- Krabb has nothing for any of it.
- OpenClaw has something for all of it. Of `cron`, it has all only at home. Of `instructions`, it has all only at home. Of `timezone`, it has all only at home. Of `channels`, it has all only at home. Of `to`, it has all only at home.
- OpenCode has nothing for any of it.
- Pi has nothing for any of it.

## Options Of One Target

What only one target has stands in a block with its name, and nobody else reads it. The page of the target explains each option. This is how
many there are, because a project cannot have all of them.

| Target | Project | Home |
| --- | --- | --- |
| Claude Code | 53 | 53 |
| Codex | 30 | 33 |
| Gemini CLI | 24 | 29 |
| Hermes | None | 14 |
| Krabb | 44 | 47 |
| OpenClaw | None | 16 |
| OpenCode | 14 | 14 |
| Pi | 19 | 23 |

Only at home:

- Codex: `network_access`, `profile`, and `writable_roots`.
- Gemini CLI: `allow_tools`, `deny_tools`, `include_directories`, `sandbox`, and `trust`.
- Krabb: `admin`, `member`, and `owner`.
- Pi: `cache_warming`, `project_trust`, `session_folder`, and `share_destination`.
