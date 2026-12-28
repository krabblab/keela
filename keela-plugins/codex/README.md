# Codex

This plugin lets Keela export, plan, apply, and remove a setup of
[Codex](https://learn.chatgpt.com/docs), for one project or for you. A setup names it as
`codex`.

Read [its page in the handbook](../../keela-handbook/targets/codex.md) for how to get it,
what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-codex
```

Its rules come from the documentation of Codex, and from its source where that leaves
something open. Each folder in `fixtures/` is a whole setup as Codex has it, with what an
export makes of it and what an apply writes.
