# Technical Handbook

How Keela is built, and why it is built that way.

## Language

The [language specification](language/README.md) grows with the implementation. Each rule has an
example, and every example runs as a test.

## Using Keela

| Page | Covers |
| --- | --- |
| [Install Keela](install.md) | The installers, checking a download, other systems, and removing Keela |
| [Commands](commands.md) | Each command, its exit codes and JSON, and the style of `keela fmt` |
| [Target Plugins](plugins.md) | How a plugin teaches Keela an agent, and how to try one |
| [Claude Code](targets/claude-code.md) | Where its plugin puts everything, its options, and what an export leaves out |
| [Codex](targets/codex.md) | The same for Codex, with profiles, secrets, and what a project cannot choose |
| [Gemini CLI](targets/gemini-cli.md) | The same for Gemini CLI, with what its rules cover, and why a project has none |
| [Hermes](targets/hermes.md) | The same for Hermes, with who can write to it, and what it does at some time |
| [OpenCode](targets/opencode.md) | The same for OpenCode, with how its rules count, and what they do not hold back |
| [OpenClaw](targets/openclaw.md) | The same for OpenClaw, with who can write to it, and what it does at some time |
| [Pi](targets/pi.md) | The same for Pi, with why it has no permissions, and what to do about it |
| [Krabb](targets/krabb.md) | The same for Krabb, with what an import takes away, and how to get it back |
| [What Each Target Has](targets/features.md) | One table for each kind of block, made from what the plugins say about themselves |
| [Errors](errors.md) | What each error means, with an example and its fix |

## Decisions

Each record states one choice that would be costly to change, what was measured, and what would
reopen it.

| Record | Decision |
| --- | --- |
| [Executables Through WebAssembly](decisions/executables.md) | Compile through WebAssembly, and pack native code with a prebuilt runtime |
| [How Keela Is Written](decisions/syntax.md) | Fields with `=`, types with a colon, lines without semicolons, and one way to write each thing |
| [How Keela Checks Types](decisions/types.md) | Types on functions and records, results that cannot get lost, and one meaning for each name |
| [How Keela Holds Values](decisions/memory.md) | One way to run code, memory that frees itself by counting, and exact decimals |
| [How Keela Gives Permissions](decisions/permissions.md) | One list in the main file, which the host enforces for each use |
| [How Keela Imports A Repository](decisions/imports.md) | One commit and its checksum, one command that fetches, and nothing that is checked out |
| [How Keela Plans A Change](decisions/plans.md) | One planner for `plan` and `apply`, and a saved plan that nobody has to trust |
| [How Keela Changes Files](decisions/applies.md) | All of a plan or nothing, with a copy until it is complete, and two questions |
| [How Keela Remembers What It Owns](decisions/ownership.md) | A record in the user's folder with checksums, and changes to single entries of shared files |
| [How Keela Talks To Targets](decisions/targets.md) | A program that runs once for each question, and proposes what only Keela writes |
