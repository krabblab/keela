# AGENTS.md

## Mission And Repository Map

Keela is a small, typed language that declares agents and ships them to a machine, as
Terraform does for clouds. It never tells an agent what to do. Setups can be planned, applied, and removed, and installing
an agent comes next:
[ROADMAP.md](ROADMAP.md) holds the contracts and the plan, and [DESIGN.md](DESIGN.md) the brand.

| Path | Holds |
| --- | --- |
| `keela/` | The command line |
| `keela-syntax/` | Source files, tokens, the syntax tree, error codes, and the formatter |
| `keela-types/` | The files of a project and the repositories that it imports, type checking, and the fields of agents and what belongs to them |
| `keela-compiler/` | Compilation to WebAssembly and from there to native code, and working out constants |
| `keela-host/` | The runtime with its values and their memory, the cache, the one place that enforces permissions, installs and runs target plugins, asks password managers for secrets, fetches imported repositories with Git and compares them with their checksums, reads what targets have, writes the files that plugins propose, downloads the programs of targets, checks them, and puts them in their places, changes single entries of shared files, knows which folders of agents are somewhere else, remembers what Keela owns, plans and applies what a setup changes, and shows what somebody changed since |
| `keela-target/` | The protocol for target plugins, what a target can take, what is wrong with a setup, what it lets a target do, where the program of a target comes from, how one becomes source without its secrets, and what plugins share to read files and make blocks of them, without vendor names |
| `keela-claude-code/` | The target plugin for Claude Code, a program of its own, with fixtures of whole setups. Its rules come from the documentation of Claude Code |
| `keela-codex/` | The same for Codex. Its rules come from the documentation of Codex, and from its source where that leaves something open |
| `keela-gemini-cli/` | The same for Gemini CLI. Its rules come from the documentation of Gemini CLI, and from its source where that leaves something open |
| `keela-hermes/` | The same for Hermes, only for a person. Its rules come from the documentation of Hermes, and from its source where that leaves something open |
| `keela-opencode/` | The same for OpenCode 2. Its rules come from the documentation of OpenCode, and from its source where that leaves something open |
| `keela-openclaw/` | The same for OpenClaw, only for a person. Its rules come from the documentation of OpenClaw, and from the program itself where that leaves something open |
| `keela-pi/` | The same for Pi. Its rules come from the documentation of Pi, and from its source where that leaves something open |
| `keela-krabb/` | The same for Krabb, which imports the file that Keela writes. Its rules and its fixtures come from the documentation of Krabb 0.1.4, and from its source where that leaves something open |
| `keela-fuzz/` | The search for source that breaks Keela, outside of the workspace |
| `keela-scripts/` | Checks that the Makefile and CI run, and what packs a release |
| `install.sh`, `install.ps1` | The installers, which each release carries with its version |
| `keela-assets/` | Brand files |
| `keela-handbook/` | How Keela is built, and the record of each decision |

A crate depends only on crates earlier in the path from source to program: syntax, target,
types, host, then compiler. The compiler also takes the engine's settings from the host, because native code loads
only into the engine it was compiled for. A target plugin depends only on `keela-target`, as one of anybody else would,
and no crate depends on it. Extend this map as modules land.

## Non-Negotiables

- Declare agents, install them, and set them up. Never hand work to one, and never add a model loop.
- Keep the core free of vendor names and behavior. Each agent or platform is a target plugin.
- Evaluate declarations without access to files, network, environment, clock, or models.
- Grant nothing by default, and enforce permissions in the host.
- Keep secrets out of source, generated files, state, logs, and exports.
- Apply exactly the plan that was shown. Never delete or overwrite something Keela does not
  own.
- Let only the core write files, and only the user install plugins.

## Don'ts

- Do not add telemetry, or silently drop a feature a target lacks.
- Do not repeat a durable step whose outcome is unknown.
- Do not add a keyword when a function or a plugin is enough.
- Do not use vague `utils`, `helpers`, `common`, `misc`, or `manager` modules.
- Do not publish a package, tag, or release unless explicitly asked.

## Engineering Principles

- Choose the simplest complete solution, and justify every abstraction and dependency.
- Treat source, packages, plugins, what they answer, and existing setups as untrusted input.
- Write errors that give the place, the problem, and the fix, and test their text.
- Treat the roadmap as planned acceptance criteria, not shipped support. Deliver tested
  increments without speculative scaffolding.

## Implementation Conventions

Use Rust with four spaces, a 100-column limit, typed errors, and bounded work. Separate
logical phases with blank lines. Comment only to explain a reason.

## Testing And Validation

Run `make precommit` while working and `make gate` before a pull request leaves draft.
Fuzz parsers and protocols, and test targets against recorded fixtures. Automated tests must
not call paid provider APIs. For documentation-only changes, check links and whitespace.

## Free Region

## Further Context

Follow [CONTRIBUTING.md](CONTRIBUTING.md) for branches, commits, issues, and pull requests, and
see [AGENTS.reference.md](AGENTS.reference.md) for decisions and evidence.

---

> Generated and maintained by [Agentskill](https://github.com/airscripts/agentskill).
> Do not touch this file. It is automatically managed by Agentskill.
