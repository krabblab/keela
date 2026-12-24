# Contributing

Thanks for helping build Keela. Pull requests are open to maintainers only. Everyone is
welcome to help with bug reports, ideas, and discussions in
[issues](https://github.com/krabblab/keela/issues).

Keela follows [Krabb's contribution rules](https://github.com/krabblab/krabb/blob/main/CONTRIBUTING.md)
wherever this guide says nothing.

## Table Of Contents

- [Set Up And Check](#set-up-and-check)
- [Branches](#branches)
- [Change Rules](#change-rules)
- [Commit Messages](#commit-messages)
- [Issues And Milestones](#issues-and-milestones)
- [Pull Requests](#pull-requests)

## Set Up And Check

Install [Rust](https://rustup.rs) 1.96 or newer, Python 3, Bash 4.4 or newer (macOS ships an
older one), and [Lefthook](https://lefthook.dev), then add the Git hook once:

```bash
make hooks
```

`make precommit` runs before each commit. It checks formatting and spacing, then runs Clippy
and the tests of every package your changes affect.

`make gate` is the complete check for one machine. It holds an
executable to 10 MB, 50 ms of startup, and 20 MB of memory, and its build to half a second, or two
for a long program. `make footprint` measures this alone. It also needs
[cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov),
[cargo-deny](https://github.com/EmbarkStudios/cargo-deny), and
[ripgrep](https://github.com/BurntSushi/ripgrep). Each package must cover at least 80% of its
lines, as in Krabb. On macOS and Windows, CI asks for 60%: use
`make coverage COVERAGE_PROFILE=platform`.

`make fuzz` searches for source that breaks Keela, for a minute unless `FUZZ_SECONDS` says otherwise.
It needs `cargo install cargo-fuzz --version 0.13.2 --locked`. Move an input that it finds from
`keela-fuzz/artifacts` to `keela-fuzz/seeds` together with the fix, and every test run reads it from
then on.

`make record` stores what the target plugins say and do: the page
[What Each Target Has](keela-handbook/targets/features.md), and what Keela answers when whole setups are exported, built,
planned, applied, edited, and removed. The tests compare with it, so record again after a change of a plugin, of a text in the
command line, or of the version, and read the difference before you commit it. The setups are the `fixtures` of each
plugin that `keela/tests/recorded/setups.rs` names, and those in `keela/tests/recorded/setups/` for several targets. Use only
made-up names and keys in there.

`make spacing` adds the blank lines the spacing check asks for, and `make help` lists the rest.
In a pull request, CI checks, tests, and builds on Linux, on x86_64 and aarch64. macOS and Windows
follow on `main` after each merge, so a pull request never waits for their runners. For a change
that depends on the platform, start the Main workflow on its branch: a manual run covers all six
targets. When `main` fails on one of them, fix that before merging more.

## Branches

Work on a branch named with one word where possible, and open a pull request into `main`.
Pull requests are merged by squash. A second long-lived branch can follow when a released
version needs fixes while the next one is being built.

## Change Rules

- Follow the [Product Contract](ROADMAP.md#product-contract) and the
  [Language Contract](ROADMAP.md#language-contract). Change a contract in its own pull
  request, with the reason.
- Keep the core free of vendor names. Behavior for one agent belongs in its target plugin.
- Change the grammar, specification, examples, and tests together.
- Follow Krabb's [COPYWRITING.md](https://github.com/krabblab/krabb/blob/main/COPYWRITING.md)
  for text people read, and this repository's [DESIGN.md](DESIGN.md) for the brand.
- Write everything in the repository in English.
- Use one precise word for names when possible, and no vague utility modules.
- Comment only to explain a reason the code cannot show.
- Add deterministic tests and documentation with every public behavior change.
- Never commit credentials, personal data, or private messages.
- Change a version only when a maintainer asks for the release.

## Commit Messages

Use lowercase Conventional Commits, with the module as the scope when one applies:

```text
feat(parser): add string interpolation
fix(codex): keep unknown settings on export
docs: describe target plugins
```

Leave documentation changes unscoped. Omit the scope for changes across the repository.

## Issues And Milestones

- Size an issue to one pull request, and split larger work into sub-issues.
- Give it a concise, Title Case title that names the outcome.
- Write a one-sentence user story with short, testable acceptance criteria, and link the
  roadmap section under Context.
- Add one type label, such as `feature` or `fix`.

Each [ROADMAP](ROADMAP.md) release gets a milestone with the same name, such as
`v0.1 | First Pinch`. The roadmap stays the plan, and its milestone tracks the work.

## Releases

A release starts by itself, and only from `main`:

1. A pull request changes the version in `Cargo.toml` and moves what is under `[Unreleased]` in the
   changelog to a section such as `## [0.1.0] - 2027-01-31`. `make record` writes the version into what is stored.
2. After the merge, Main tests that commit on all six systems. When it fails, nothing is released, and
   a pull request with the fix follows.
3. Release then packs each system, installs that as a person would, builds a program with it, and
   publishes exactly those files with checksums, provenance, and the notes from the changelog.

A version that is released already is never released again. Nothing at all is released as long as the
repository variable `KEELA_RELEASES` is not `on`.

A run of the Release workflow by hand is a dry run, which does everything except publishing. With its
option `publish`, it tries a release again that failed on the way.

## Pull Requests

Keep one logical change per pull request. Fill in every section of the template, add the
matching label, and close or reference its issue. Describe the behavior, the effect on
security, and how the change was tested.
