# What Each Target Has

<!-- `make record` makes this page from what the plugins say about themselves. Do not change it by hand. -->

What a [setup](../language/setups.md) can say, and which agent has something for it:

- **Yes**: the target has it.
- **In part**: it has some of it, and the words below the table say what.
- **No**: it has nothing for it, and `keela check` says so before anything changes.

**Yes means that something arrives, not that it works the same.** The `skills`, `mcp`, and `agents` of an agent can reach the whole
conversation. A `model` is passed on as it stands, so choose one that each target has.

**Before you move a setup, look at its blocks for one target.** Another target does not read them, and `keela check` does not say so, also
when they hold limits.

**No does not mean that a target has no limits.** Codex has `sandbox_mode`, and Krabb has `preset`, each in its own block. Krabb keeps
its instructions in its own home, where `krabb hatch` changes them.

A few rules only show in `keela plan`, such as what a project cannot choose for everyone who works there. The page of each target
has them, and how it does what stands here.

## Targets

- [Claude Code](claude-code.md) is `claude_code` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Codex](codex.md) is `codex` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Gemini CLI](gemini-cli.md) is `gemini_cli` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [Krabb](krabb.md) is `krabb` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.
- [OpenCode](opencode.md) is `opencode` in a setup. Its plugin has the version 0.1.0, and works in a project and at home.

## Agents

The fields of [`agent`](../language/setups.md#agents).

| Field | Claude Code | Codex | Gemini CLI | Krabb | OpenCode |
| --- | --- | --- | --- | --- | --- |
| `description` | Yes | Yes | Yes | No | Yes |
| `instructions` | Yes | Yes | Yes | Yes | Yes |
| `model` | Yes | Yes | Yes | Yes | Yes |
| `tools` | Yes | No | Yes | No | Yes |
| `skills` | Yes | Yes | Yes | No | Yes |
| `mcp` | Yes | Yes | Yes | No | Yes |
| `hooks` | Yes | No | No | No | No |
| `agents` | Yes | No | No | No | Yes |
| `allow` | No | No | No | No | No |
| `confirm` | No | No | No | No | No |
| `deny` | No | No | No | No | No |

The same in words:

- Claude Code has nothing for `allow`, `confirm`, and `deny`.
- Codex has nothing for `tools`, `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- Gemini CLI has nothing for `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- Krabb has nothing for `description`, `tools`, `skills`, `mcp`, `hooks`, `agents`, `allow`, `confirm`, and `deny`.
- OpenCode has nothing for `hooks`, `allow`, `confirm`, and `deny`.

## Setups

The fields of [`setup`](../language/setups.md#setups).

| Field | Claude Code | Codex | Gemini CLI | Krabb | OpenCode |
| --- | --- | --- | --- | --- | --- |
| `instructions` | Yes | Yes | Yes | No | Yes |
| `model` | Yes | Yes | Yes | Yes | Yes |
| `tools` | No | No | No | No | No |
| `skills` | Yes | Yes | Yes | No | Yes |
| `mcp` | Yes | Yes | Yes | No | Yes |
| `hooks` | Yes | Yes | Yes | No | No |
| `agents` | Yes | Yes | Yes | Yes | Yes |
| `allow` | Yes | No | In part | No | Yes |
| `confirm` | Yes | No | In part | No | Yes |
| `deny` | Yes | No | In part | No | Yes |

The same in words:

- Claude Code has nothing for `tools`.
- Codex has nothing for `tools`, `allow`, `confirm`, and `deny`.
- Gemini CLI has nothing for `tools`. Of `allow`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`. Of `confirm`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`. Of `deny`, only at home, it has `run`, and nothing for `read`, `write`, and `connect`.
- Krabb has nothing for `instructions`, `tools`, `skills`, `mcp`, `hooks`, `allow`, `confirm`, and `deny`.
- OpenCode has nothing for `tools` and `hooks`.

## Skills

The fields of [`skill`](../language/setups.md#skills).

| Field | Claude Code | Codex | Gemini CLI | Krabb | OpenCode |
| --- | --- | --- | --- | --- | --- |
| `description` | Yes | Yes | Yes | No | Yes |
| `instructions` | Yes | Yes | Yes | No | Yes |
| `files` | Yes | Yes | Yes | No | Yes |

The same in words:

- Claude Code has all of it.
- Codex has all of it.
- Gemini CLI has all of it.
- Krabb has nothing for any of it.
- OpenCode has all of it.

## Hooks

The fields of [`hook`](../language/setups.md#hooks).

| Field | Claude Code | Codex | Gemini CLI | Krabb | OpenCode |
| --- | --- | --- | --- | --- | --- |
| `on` | Yes | Yes | Yes | No | No |
| `run` | Yes | Yes | Yes | No | No |
| `tools` | Yes | In part | Yes | No | No |
| `timeout` | Yes | Yes | Yes | No | No |

The same in words:

- Claude Code has all of it.
- Codex has something for all of it. Of `tools`, it has `edit` and `run`, and nothing for `read`, `search`, `fetch`, and `web_search`.
- Gemini CLI has all of it.
- Krabb has nothing for any of it.
- OpenCode has nothing for any of it.

## MCP Servers

The fields of [`mcp`](../language/setups.md#mcp-servers).

| Field | Claude Code | Codex | Gemini CLI | Krabb | OpenCode |
| --- | --- | --- | --- | --- | --- |
| `run` | Yes | Yes | Yes | No | Yes |
| `environment` | Yes | Yes | Yes | No | Yes |
| `url` | Yes | Yes | Yes | No | Yes |
| `headers` | Yes | Yes | Yes | No | Yes |

The same in words:

- Claude Code has all of it.
- Codex has all of it.
- Gemini CLI has all of it.
- Krabb has nothing for any of it.
- OpenCode has all of it.

## Options Of One Target

What only one target has stands in a block with its name, and nobody else reads it. The page of the target explains each option. This is how
many there are, because a project cannot have all of them.

| Target | Project | Home |
| --- | --- | --- |
| Claude Code | 53 | 53 |
| Codex | 30 | 33 |
| Gemini CLI | 26 | 31 |
| Krabb | 44 | 47 |
| OpenCode | 14 | 14 |

Only at home:

- Codex: `network_access`, `profile`, and `writable_roots`.
- Gemini CLI: `allow_tools`, `confirm_tools`, `deny_tools`, `include_directories`, and `trust`.
- Krabb: `admin`, `member`, and `owner`.
