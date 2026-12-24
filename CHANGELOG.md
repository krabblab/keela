# Changelog

All notable Keela changes are documented here using Keep a Changelog and
Semantic Versioning.

## [Unreleased]

### Added

- Write programs with values, functions, lists, maps, and your own types, and run them with `keela run`.
- `keela check` finds the mistakes in a program, and says where each one is and how to fix it.
- Describe agents, skills, hooks, and MCP servers in typed fields. `keela check` finds what would not work, and `keela explain` shows every field.
- Name a secret with `secret("NAME")`. Its value never enters your source.
- Write a plugin for any agent. It answers questions in JSON, only Keela writes files, and `keela target test` tells you what is missing. It can also say how its agent is started for work.
- Try a plugin with whole setups: `keela target test --fixtures FOLDER` exports each one, writes and applies it, and compares the answers with those that `--record` stored.
- Set up Claude Code, for a project or for yourself: instructions, settings, permissions, skills, subagents, hooks, MCP servers, and plugins. `keela export claude_code` turns what you have into source, and what it cannot say is named.
- Set up Codex, for a project or for yourself: instructions, settings, approvals, profiles, MCP servers, skills, subagents, and hooks. A project cannot turn off questions or the sandbox for everyone who works there.
- Set up Krabb, for a project or for yourself: models, presets and roles, channels, clients, agents, limits, and plugins, in a `Krabbfile` that `krabb import` takes. The whole file belongs to your setups, a channel that names nobody gets no tools, and a project cannot name people, run commands, or turn off questions for everyone who imports it.
- Compare the targets in one page of tables, [What Each Target Has](keela-handbook/targets/features.md), which is made from what the plugins say about themselves.
- Install a plugin with `keela target add`. Keela keeps the exact file that you trusted, and `keela check --target` compares a setup with it.
- Build the files of a setup with `keela build`, into a folder that no agent reads. Secrets stay names, and Keela tells you where their values belong.
- Write the setup that you have as Keela source with `keela export`. Keys of servers become names, and Keela asks when other text looks like a secret.
- See what a setup would change with `keela plan`: every file and entry, what could run then, and which of it gets a secret. It changes nothing.
- See everything of yours in the way with one `keela plan`, with advice for each entry: remove what the setup has already, or bring over what it lacks.
- Find out in a script whether anything is not as a setup says, with `keela plan --check` or the field `differs`. The last line of `keela plan` and `keela apply` says so, too, also when somebody deleted something.
- See which commands are left to you after a plan and an apply, such as an import or a restart, each with its reason. Keela never runs one, and `keela plan --commands` shows them again. `keela target add` says which programs a plugin can name for that.
- Get a warning when a file of yours hides what a setup writes. Keela only looks whether it is there.
- Give a setup to your agents with `keela apply`, and take it away with `keela remove`. Keela asks first, asks once more before anything new can run, does all of it or nothing, and never changes what you wrote yourself.
- Notice what somebody changed since Keela wrote it. `keela plan` shows it as `drift` with a difference and without secrets, and it stays until you name it with `--overwrite` or agree to it.
- Use a setup from a Git repository with `keela import add`. The source names one commit, `keela.lock` keeps the checksum of its files, and another checksum is refused. Only `keela import` fetches anything, and it runs nothing from the repository.
- `keela fmt` lays out files in one style.
- `keela build` puts a program into one executable, for Linux, macOS, and Windows, that needs nothing else.
- Name the targets whose agents a program can ask, with `ask` in `allow`. Before it runs, Keela shows which program is started, what each agent may do, and which limits nobody holds. It also says when something that may be written can run anything, such as the settings of an agent.
- Give work to an agent with `ask`, and get its answer as a text, or with `as` as a value of a type, which Keela checks. Keela starts the agent, gives it 10 minutes or its own `timeout`, and ends everything that it started, also when you stop the program. At most 4 agents work at once. Claude Code and Codex can be asked. Krabb cannot yet.
- Read and write files, run commands, and ask hosts over HTTP. A program lists what it needs in `allow`, and you agree before it runs.
- Install Keela with one command, which checks what it downloads.
