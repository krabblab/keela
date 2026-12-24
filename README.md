# Keela

[![Checks](https://img.shields.io/github/actions/workflow/status/krabblab/keela/main.yml?branch=main&label=Checks)](https://github.com/krabblab/keela/actions/workflows/main.yml?query=branch%3Amain)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fkrabblab%2Fkeela%2Fbadges%2Fcoverage.json)](https://github.com/krabblab/keela/actions/workflows/main.yml?query=branch%3Amain)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-0A5C55)](LICENSE)
[![Rust: 2024](https://img.shields.io/badge/Rust-2024-0A5C55)](https://www.rust-lang.org/)

![Keela: the language to define, script and share AI agents](keela-assets/brand/png/keela-social-preview-light-1280x640.png)

`A little claw with big plans.`

Keela is a small, typed language for agents. Use it to declare the agents a machine should
have, install them, and ship the same declaration to other machines and other agents.

It belongs to no single vendor. Krabb, Claude Code, Codex, and others are equal targets,
and each one is a plugin.

> Keela is at the design stage. There is no release to [install](keela-handbook/install.md) yet, and
> everything below may change.

## Table Of Contents

- [A First Look](#a-first-look)
- [How It Works](#how-it-works)
- [Documentation](#documentation)
- [Development](#development)
- [Support](#support)
- [License](#license)

## A First Look

This is how Keela is written. One function describes a reviewer, and a loop gives one for each
language to Claude Code and to Codex. Programs without a setup can be checked, formatted, and run
already. Setting agents up comes next, and installing them after that, so this example cannot be
checked yet:

```keela
fn reviewer(language: String) -> Agent {
  return agent "{language}-reviewer" {
    description = "Reviews {language} code"
    instructions = "Look for mistakes first, and for style last."
  }
}

pub setup laptop {
  targets = [claude_code, codex]
  instructions = "Run the tests before you say that something works."
  agents = for language in ["rust", "go"] { reviewer(language) }

  claude_code { permission_mode = "plan" }
  codex { sandbox_mode = "workspace-write" }
}
```

The [language specification](keela-handbook/language/README.md) explains what works today.

## How It Works

Every file ends in `.keela`, and the command decides what happens to it:

| Command | Does |
| --- | --- |
| `keela check` | Finds mistakes, without running anything. Works today. |
| `keela fmt` | Lays out files in one style. Works today. |
| `keela export` | Turns an existing agent setup into code, with secrets replaced by references. |
| `keela build` | Generates the agent's own files, to inspect or copy by hand, or an executable from a script, which works today. |
| `keela plan` | Shows what applying a setup would change. |
| `keela apply` | Makes those changes and records what Keela owns. |
| `keela remove` | Removes an applied setup, touching only what Keela owns. |
| `keela run` | Runs the file's `main` function as a script. Works today. |

Evaluating a setup has no access to files, network, or models, so it cannot touch your
machine. Applying one can, so review its hooks, commands, MCP servers, and instructions in the
plan first. Keela sets agents up and never tells them what to do.

## Documentation

- [Roadmap](ROADMAP.md): the product and language contracts, and what each release delivers
- [Design](DESIGN.md): the logo, colors, type, and brand rules
- [Language](keela-handbook/language/README.md): the specification, with an example of every rule
- [Handbook](keela-handbook/README.md): how Keela is built, and the decisions behind it
- [Contributing](CONTRIBUTING.md): how changes are made
- [Agent guidance](AGENTS.md): rules for coding agents working in this repository

## Development

Keela is written in Rust. It reads source files and packs a program into one executable, and
its blocks for agents come next, as planned in [v0.1](ROADMAP.md#v01--first-pinch). To build
what is there:

```bash
make build
```

[Contributing](CONTRIBUTING.md#set-up-and-check) lists the tools and the checks.

## Support

Read the [support guide](https://github.com/krabblab/.github/blob/main/SUPPORT.md) before
asking for help, and the
[security policy](https://github.com/krabblab/.github/blob/main/SECURITY.md) before reporting
a vulnerability.

## License

Keela's code is licensed under [Apache-2.0](LICENSE). The license does not cover the Keela
name or its brand assets.
