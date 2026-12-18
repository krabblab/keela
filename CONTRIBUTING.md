# Contributing

Thanks for helping build Keela. Pull requests are open to maintainers only. Everyone is
welcome to help with bug reports, ideas, and discussions in
[issues](https://github.com/krabblab/keela/issues).

Keela follows [Krabb's contribution rules](https://github.com/krabblab/krabb/blob/main/CONTRIBUTING.md)
wherever this guide says nothing.

## Table Of Contents

- [Branches](#branches)
- [Change Rules](#change-rules)
- [Commit Messages](#commit-messages)
- [Issues And Milestones](#issues-and-milestones)
- [Pull Requests](#pull-requests)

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
  for text people read, and its
  [DESIGN.md](https://github.com/krabblab/krabb/blob/main/DESIGN.md) for the shared brand.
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

## Pull Requests

Keep one logical change per pull request. Fill in every section of the template, add the
matching label, and close or reference its issue. Describe the behavior, the effect on
security, and how the change was tested.
