# Changelog

All notable Keela changes are documented here using Keep a Changelog and
Semantic Versioning.

## [Unreleased]

### Added

- Write programs with values, functions, lists, maps, and your own types, and run them with `keela run`.
- `keela check` finds the mistakes in a program, and says where each one is and how to fix it.
- Describe agents, skills, hooks, and MCP servers in typed fields. `keela check` finds what would not work, and `keela explain` shows every field.
- Describe what a personal agent needs: channels that answer only the people and groups that you name, work that begins at some time, and whether it remembers things. Krabb takes the people of a channel, and other agents follow.
- Hear which limits a setup loses when it goes to another agent, such as a sandbox that only Claude Code has.
- Write `skill release_notes`, and every agent finds it as `release-notes`, by the rules for skills that agents share.
- Name a secret with `secret("NAME")`. Its value never enters your source.
- Use every option that an agent reads, in a project, too. The plan shows each one that a target has for itself, and asks before it counts.
- See an edit in a part that the setup has no more in every plan, until you overwrite it or take it into the setup.
- Say with `keela folder add` where a folder of an agent really is, as in a repository with your settings.
- Take the value of a secret from 1Password, Bitwarden, or pass with `keela secret add`. Keela notes the place for you alone, and never the value.
- Write a plugin for any agent. It answers questions in JSON, only Keela writes files, and `keela target test` tells you what is missing. In files that you share with it, it owns single entries, in JSON, TOML, YAML, and `.env`. In a list that an agent changes, too, it owns single fields of its own records, and Keela holds the lock of the agent for that. It can also say how a program takes the file that Keela wrote, and where the program comes from. `keela target add` shows where Keela could download from.
- Try a plugin with whole setups: `keela target test --fixtures FOLDER` exports each one, writes and applies it, and compares the answers with those that `--record` stored.
- Set up Claude Code, for a project or for yourself: instructions, settings, permissions, skills, subagents, hooks, MCP servers, and plugins. `keela export claude_code` turns what you have into source, and what it cannot say is named.
- Set up Codex, for a project or for yourself: instructions, settings, approvals, profiles, MCP servers, skills, subagents, and hooks.
- Set up OpenCode, for a project or for yourself: instructions, settings, permissions, skills, agents with only the tools that you name, and MCP servers. With a `version`, Keela installs it, too.
- Set up Gemini CLI, for a project or for yourself: instructions, settings, skills, agents with only the tools that you name, MCP servers, and hooks. With a `version`, Keela installs it, too, where Node.js is. With `--home`, also which commands and tools it can use.
- Set up Pi, for a project or for yourself: instructions, the model, settings, skills, and MCP servers. With a `version`, Keela installs it, too. Pi asks nobody before it does something, so it has nothing for permissions, and Keela says so.
- Set up OpenClaw for yourself: instructions, the model, settings, skills, MCP servers, memory, and channels on Telegram, Discord, and WhatsApp that answer only those whom you name. For a schedule, Keela writes what to do, and shows the one command that sets the time.
- Set up Hermes for yourself: instructions, the model, settings, skills, MCP servers, memory, channels on Telegram, Discord, and WhatsApp that answer only those whom you name, and schedules. Keela changes its jobs while it holds the lock of Hermes, and touches nothing that Hermes keeps beside them.
- Set up Krabb, for a project or for yourself: models, presets and roles, channels, clients, agents, limits, and plugins, in a `Krabbfile`. The whole file belongs to your setups, and a channel that names nobody gets no tools.
- Compare the targets in one page of tables, [What Each Target Has](keela-handbook/targets/features.md), which is made from what the plugins say about themselves.
- Add an agent by its name, as in `keela target add codex`: its plugin comes with Keela. `keela target list` shows the others, and what an update of Keela has in another version.
- Install a plugin with `keela target add`. Keela keeps the exact file that you trusted, and `keela check --target` compares a setup with it.
- Build the files of a setup with `keela build`, into a folder that no agent reads. Secrets stay names, and Keela tells you where their values belong.
- Write the setup that you have as Keela source with `keela export`. Keys of servers become names, and Keela asks when other text looks like a secret.
- See at a glance what happens: a tree for each agent, a color for each kind of change, and one next step at the end. `NO_COLOR` and pipes get the same text without colors.
- Switch to another agent by changing one word in `targets`. Keela names everything that the new agent has nothing for, with its place in the source, and stops when it could not hold a limit such as `deny`.
- See what a setup would change with `keela plan`: every file and entry, what could run then, and which of it gets a secret. It changes nothing.
- Keep the value of a secret covered in what somebody changed, also after the setup dropped that secret.
- Get a warning when a secret goes into a file that Git has or does not ignore, or that others on your computer can read, with what to do about it.
- See everything of yours in the way with one `keela plan`, with advice for each entry: remove what the setup has already, or bring over what it lacks.
- Find out in a script whether anything is not as a setup says, with `keela plan --check` or the field `differs`. The end of `keela plan` and `keela apply` says so, too, also when somebody deleted something.
- See which commands are left to you after a plan and an apply, each with its reason. `keela plan --commands` shows them again. `keela target add` says which programs a plugin can name for that.
- Set up Krabb itself, and not only its file: `keela apply` has it import the `Krabbfile` and start again, once you agreed to the plan. It keeps a copy first, says when something did not arrive, runs no program that came with a project, takes over a Krabb that somebody else set up only with your word, and leaves one that would lose something to you. `--files-only` writes only the file.
- Install the program of a target with its settings: `version = "1.4.0"` or `"latest"` in its block, and `keela apply --home`. The plan names the version and its source, Keela checks the SHA-256 before anything changes, warns before it touches a program of somebody else, and `keela remove` takes away only what Keela installed. A script needs `--install`. It works for Claude Code, which stops updating itself then, for Codex, and for Krabb, which gets its file in the same apply and goes to other versions with `krabb update`.
- Get a warning when a file of yours hides what a setup writes, or when a new file of the setup hides one of yours. Keela only looks whether it is there.
- See where in your source it stands when an agent cannot take something, and in several of its parts at once.
- Hear when a variable such as `CODEX_HOME` has an agent look for its folder somewhere else, with the command that tells Keela.
- See the official command for OpenClaw or Hermes when it is not installed. Keela never runs it.
- See how to take a command back that you ran, once the setup has the file no more that it was about, such as a schedule of OpenClaw.
- Give a setup to your agents with `keela apply`, and take it away with `keela remove`. Keela asks first, asks once more before anything new can run, does all of it or nothing, and never changes what you wrote yourself.
- Notice what somebody changed since Keela wrote it. `keela plan` shows it as `drift` with a difference and without secrets, and it stays until you name it with `--overwrite` or agree to it.
- Use a setup from a Git repository with `keela import add`. The source names one commit, `keela.lock` keeps the checksum of its files, and another checksum is refused. Only `keela import` fetches anything, and it runs nothing from the repository. `--folder` takes one folder of a larger one, and a private one works with the login that Git has saved.
- `keela fmt` lays out files in one style.
- `keela build` puts a program into one executable, for Linux, macOS, and Windows, that needs nothing else.
- Read and write files, run commands, and ask hosts over HTTP. A program lists what it needs in `allow`, and you agree before it runs.
- Install Keela with one command, which checks what it downloads.
