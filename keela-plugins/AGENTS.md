# AGENTS.md

## Scope

- Path: keela-plugins
- Parent: .
- Inheritance: additive

## Mission And Repository Map

Each folder is the target plugin for one agent: a program of its own with a README, its rules
in the sources, and whole setups in the fixtures. Its package and its program are called
`keela-plugin-` and the name of the folder.

## Non-Negotiables

- Depend only on `keela-target`, as a plugin of anybody else would. No crate depends on one,
  except on its tests.
- Read and propose files, and never write one. Only the core writes.
- Keep vendor names and behavior in here, and out of the core.
- Take rules from the documentation of the agent, or from its source where that leaves
  something open, and never from memory.
- Name what an agent lacks instead of dropping it silently.

## Quick Start

```bash
cargo test --locked -p keela-plugin-codex
make record
```

## Testing And Validation

Compare every fixture both ways: what an export makes of it, and what an apply writes. Look at
the difference after `make record` before you commit it. Never call a platform in a test.

## Free Region

## Further Context

Inherit [root guidance](../AGENTS.md). [The handbook](../keela-handbook/README.md) has the
protocol and a page for each target.

---

> Generated and maintained by [Agentskill](https://github.com/airscripts/agentskill).
> Do not touch this file. It is automatically managed by Agentskill.
