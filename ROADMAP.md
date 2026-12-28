# Roadmap

Keela is a small, typed language for agents. People use it to declare the agents a machine
should have, install them, and ship the same declaration to other machines and other agents.
It belongs to no single vendor: Krabb, Claude Code, Codex, and others are equal targets.

This is a delivery plan, not a claim that the described features already ship.
Versions express dependency and product priority. Milestone due dates are targets
that keep releases in order, not promises. Merge useful increments within each
milestone. A release ships only when all its parts meet their acceptance.

## Table Of Contents

- [Product Contract](#product-contract)
- [Language Contract](#language-contract)
- [Release Policy](#release-policy)
- [Engineering Gates](#engineering-gates)
- [v0.1 | First Pinch](#v01--first-pinch)
- [v0.2 | Wide Grasp](#v02--wide-grasp)
- [v0.3 | Long Reach](#v03--long-reach)
- [v0.4 | Friendly Wave](#v04--friendly-wave)
- [v0.5 | Firm Grip](#v05--firm-grip)
- [v0.6 | Linked Claws](#v06--linked-claws)
- [v0.7 | Sharp Edge](#v07--sharp-edge)
- [v1.0 | Iron Claw](#v10--iron-claw)

## Product Contract

- Answer one request better than anything else: "I like your setup." Export it as code,
  share it, and apply it on another machine or to another agent.
- Serve everyone who works with agents: people who only read and adjust a file, developers,
  teams that run many agents, and agents that write Keela themselves.
- Declare agents, install them, and set them up. Keela never tells an agent what to do: it
  sends no prompt, and it contains no model loop of its own.
- Keep one contract for every agent, as infrastructure tools do for every cloud. Functions and
  loops compute declarations, so a complex setup stays short, and scripts do the work around
  applying it.
- Cover agents, agent operating systems, runtimes, and agent platforms. General cloud
  infrastructure is out of scope.
- Stay neutral. The core knows no vendor, and every target is a plugin with its own typed
  options. A feature the target lacks is a compile error unless the source marks it optional,
  and an omitted optional feature is always reported.
- Leave no lock-in. Generated files are ordinary files that keep working without Keela.
- Send nothing anywhere the user did not configure. Keela has no telemetry.

## Language Contract

- Keep one file type, `.keela`, and one grammar. The command decides what happens:
  `build`, `plan`, `apply`, and `test` evaluate declarations, and `run` executes `main`.
  `build` also turns a file with `main` into an executable.
- Evaluate declarations with no access to files, network, environment, clock, or models.
  Loops and functions may compute declarations, and the same source always gives the same
  result. Evaluating a stranger's setup therefore cannot touch the machine. Applying it can,
  so Keela shows what it would run before it does.
- Use braces and blocks. A new line ends a statement, and indentation has no meaning. Keep
  the grammar small and regular, so people, formatters, and models all get it right.
- Check types before anything runs, and infer them wherever possible. Leaving the type
  system takes an explicit mark in the source.
- Return failures as results, passed up with `?`. There are no exceptions.
- Manage memory automatically, with immutable values by default and no lifetimes to learn.
- Grant nothing by default. A program states the files, hosts, and commands it needs, the user
  approves that list, and the host enforces it.
- Compile through WebAssembly to one self-contained native executable. Users install no
  virtual machine, toolchain, or linker.
- Prefer one clear way to write each thing. A new keyword must earn its place.

## Release Policy

- All v0.x releases are unstable and may change the grammar, standard library, state format,
  and plugin protocol. State breaking changes clearly, and have `keela fmt` or a dedicated
  command rewrite old source wherever that is possible.
- Let only the user install a plugin, pinned by checksum. A setup may name the plugin it
  needs and never installs it. Plugins run with the user's rights, so present them as programs
  to trust, not as sandboxed code.
- Version the language, the state format, and the target protocol separately. Reject an
  unknown version before changing anything.
- Publish target plugins independently of the compiler. An agent that changes its format
  must not wait for a Keela release.
- Publish binaries for Linux, macOS, and Windows on x86_64 and aarch64, with checksums and
  provenance. Users need neither Git nor Cargo to install Keela.

## Engineering Gates

These requirements apply to every milestone.

- Choose the simplest design that meets the actual requirements. Keep small modules, typed
  errors, and bounded work, and record consequential language decisions with their reasons.
- Treat every source file, package, plugin, and existing configuration as untrusted input.
  Bound parsing, evaluation, memory, and output size.
- Make errors a feature: give the file, line, and column, say what is wrong, and suggest the
  fix. Test the text of errors, because people and models both repair code from it.
- Keep secrets out of source, generated files, state, logs, and exports. Store only named
  references to them.
- Fuzz the parser, type checker, state reader, and plugin protocol. Formatting a file twice
  must change nothing, and formatting must never change its meaning.
- Test targets against recorded fixtures of real setups. Automated tests never call paid
  provider APIs.
- Measure compile time, startup, executable size, and memory from v0.1, and set regression
  budgets before optimizing.
- Run formatting, Clippy, tests, documentation, and security checks on every supported
  system, with the same coverage baseline as Krabb.

## v0.1 | First Pinch

The base of the language, and setups as code for the first eight agents.

### Foundation

Prove the risky choice first, then build the smallest complete language on it.

- Prototype the whole path on all six supported platforms before building on it: a small
  program compiled through WebAssembly and packed into one native executable. Record its
  size, startup time, and build time, and revisit the design if they disappoint.
- Write the language specification beside the implementation, with every rule shown by an
  example that also runs as a test.
- Deliver the lexer, parser, type checker, and formatter. Include strings with
  interpolation, numbers, booleans, lists, maps, records, enums, functions, conditions,
  loops, matching, results, and modules within a project.
- Add declared permissions, enforced by the host, and a small standard library for files,
  processes, and HTTP that works only within them.
- Add units that agents need, such as durations, money, and tokens, so seconds cannot be
  confused with minutes, or a price with a count.
- Provide `keela check`, `fmt`, `run`, and `build`, with readable output and stable JSON.

Acceptance: a new user installs one binary, writes a program from the guide, and runs it as
a script and as a self-contained executable on every supported platform. An undeclared file,
host, or command is refused in both forms.

### Setups

Describe a complete agent setup once, and use it anywhere.

- Declare agents with their instructions, model, tools, skills, MCP servers, hooks,
  permissions, and subagents through typed, documented fields.
- Export an existing setup with `keela export`. Replace every environment and header value
  with a reference, and flag other text that looks like a secret for review. List anything it
  could not represent, and never claim a complete export when it is partial.
- Generate a target's own files with `keela build`, into a separate folder the user can
  inspect, commit, or copy by hand.
- Preview changes with `keela plan` and make them with `keela apply`, on the local machine.
  Show each file, command, hook, MCP server, and permission that the setup would add or
  change, and which of them receives each secret.
- Apply exactly the plan that was shown, and nothing else. Ask separately before adding
  anything that can run code, and never write through a path or link that leaves the target's
  own folders.
- Record what Keela owns in a state file, and treat that file as untrusted input. Track
  ownership per file, and per entry inside files shared with the user. Detect edits made
  outside Keela, change or delete only what still matches what Keela wrote, and leave every
  other entry untouched.
- Restore the previous files if an apply fails. Keep recovery copies on the machine, readable
  only by their owner, and delete them after success, because they may hold secrets.
- Remove an applied setup with `keela remove`, touching only what Keela owns.
- Import a setup from a Git address with a pinned revision and a recorded checksum.
- Describe the channels, schedules, and memory of personal agents in words that every agent
  shares, without adding one vendor's concepts to the core.

Acceptance: one person exports a working setup and shares the repository. Another previews
it, applies it on a different operating system, and removes it again with their own files
untouched and no secret shared.

### Targets

- Define the target protocol: what a plugin can describe, export, generate, plan, and apply,
  with conformance tests that any author can run. Plugins return proposed changes, and only
  the core writes them.
- Ship each agent as a plugin: Codex, Claude Code, Krabb, OpenCode, Gemini CLI, Pi, OpenClaw,
  and Hermes. Settle the protocol on the first three, and correct it where the others expose
  a weakness.
- Publish a table of the features each target supports, generated from the plugins.

Acceptance: the eight targets pass the same conformance tests, one shared setup applies to
all of them, and a setup moves between a coding agent and a personal agent with every
difference reported before anything changes.

### Installation

Take a machine that has Keela and its plugins to a working agent with one file.

- Let a setup say which agent belongs on the machine, and which version, in the same words for
  every target.
- Let the plugin name the official source, never the setup, so a stranger's file cannot choose
  what is downloaded.
- Show in the plan what would be installed, from where, and how it is checked. Ask separately
  before installing it, and do that before its settings are written.
- Change no settings when an install fails.
- Leave an agent alone that is there already in a fitting version. Warn before touching one
  that somebody else set up.
- Remove only an agent that Keela installed.

Acceptance: on a machine that has the plugins and no agent, one `keela apply` installs any of
the eight agents at the declared version and sets it up. A second `apply` changes nothing.

## v0.2 | Wide Grasp

Keela for any agent that someone adds, in the editor that someone uses.

- Document how to write, test, and publish a target, with a template that passes the
  conformance tests as it is generated.
- Check with `keela test` what a setup would produce, without touching a machine.
- Let a setup name steps that run before and after its apply, with the permissions they
  declare. Show them in the plan, and ask for them separately, because they run code. A script
  never starts an apply itself.
- Install an agent for the folder of one project, not only for the whole account.
- Show colors, errors, and formatting in VS Code, Zed, Neovim, and the JetBrains editors.
  Build them on one small language server and on shared grammars, so each extension stays
  thin.

Acceptance: an outside author publishes a working target from the guide alone, a tested setup
runs its own steps around an apply, one project gets its own version of an agent, and all four
editors show colors, the errors of `keela check`, and the layout of `keela fmt`.

## v0.3 | Long Reach

The same setup, applied to other machines.

- Install and set up agents on remote machines over SSH, with the same preview, ownership, and
  recovery rules as a local apply. Verify host keys, and ask for nothing more than a login.
- Send along Keela and the plugins that fit the system of that machine, checked by checksum.
  They stay there with the record of what Keela owns, so a local `keela plan` shows the same.
- Declare machines and groups in Keela. One plan shows all of them, with the machine on which
  each secret is resolved.
- Apply in stages, stop at the first failure, and leave the remaining machines unchanged.
- Add durable functions that record each finished step, so a script or a rollout can stop,
  resume after a restart, and never repeat a completed step. Report a step with an unknown
  outcome instead of running it again.
- Add retry rules that apply only to work declared safe to repeat.
- Let a script wait until a person decides. Bind each answer to the exact action that was
  shown, and expire it.

Acceptance: one plan installs and sets up agents on a laptop and two remote servers, stops at
a failure with the remaining machines unchanged, waits for a person's approval, and goes on
after a restart without repeating finished work.

## v0.4 | Friendly Wave

Setups and packages that people find, trust, and reuse.

- Distribute packages and targets through Git and GHCR, with a lockfile, checksums, and
  version ranges.
- Open a gallery of shared setups on the Keela site. Show what each one installs, runs, and
  may access, before anyone applies it.
- Scan published setups for secrets, show their provenance, and let maintainers review
  reports and withdraw entries.
- Let people adjust an imported setup without editing it, and update it later while keeping
  their own changes.

Acceptance: a person finds a setup in the gallery, understands its access, applies it with
their own changes, and later updates it without losing them.

## v0.5 | Firm Grip

Many machines and platforms, kept in order by a team.

- Add shared state with locking, so a team cannot apply over each other. Keep it
  self-hostable.
- Run Keela from CI, with the plan shown in the pull request before it is applied.
- Check machines on a schedule or after an event, report drift across all of them in one view,
  and correct it where the team allows that. Protect against loops.
- Extend the target protocol to hosted platforms, and prove it against a small reference
  platform. Document how to write one. The Krabb Kloud target follows with Krabb Kloud v0.5
  through the same public protocol, and does not hold this release.

Acceptance: one reviewed change reaches several machines and the reference platform, two
people cannot apply over each other, and an edit made by hand is reported by the next
scheduled check.

## v0.6 | Linked Claws

Teams of agents declared as one setup. Keela installs and connects them, and never runs their
work.

- Declare several agents with their roles, and who may delegate to whom, following Krabb's
  Orchestrator, Executor, and Subexecutor model where the target supports it.
- Declare how the agents of a team reach each other, across vendors and machines, with
  explicit grants for what each may see.
- Report what a target cannot express, and show every connection and grant in the plan.

Acceptance: one setup installs a team of agents from two vendors on two machines, connects
them with only the declared grants, and removes the team again.

## v0.7 | Sharp Edge

A pleasure to write, and fast everywhere.

- Extend the language server with completion, navigation, and safe renames, in all four
  editors.
- Add a browser playground that checks and previews setups without an installation.
- Publish a compact reference written for models, and measure how often they write correct
  Keela with it.
- Meet published budgets for compile time, startup, executable size, and memory.
- Complete an independent security review of evaluation, permissions, packages, and apply.
- Freeze the grammar and protocols planned for v1.0, and provide the tools to migrate.

Acceptance: a newcomer writes and applies a first setup in minutes, and every published
performance and security claim is backed by a repeatable test.

## v1.0 | Iron Claw

A language people can rely on for years.

- Source written for v1.0 keeps compiling through every v1.x release.
- The language, state format, and target protocol have published specifications and
  compatibility rules, so others can build their own implementations.
- Permissions, secrets, ownership, and recovery hold as documented on every supported
  platform.
- Language changes follow a public proposal process.
- Official targets declare the agent versions they support, and follow changes within a
  published time.
