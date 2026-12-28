# Hermes

This plugin lets Keela export, plan, apply, and remove a setup of
[Hermes](https://hermes-agent.nousresearch.com/docs), for one person. A setup names it as
`hermes`.

Read [its page in the handbook](../../keela-handbook/targets/hermes.md) for how to get it,
what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-hermes
```

Its rules come from the documentation of Hermes, and from its source where that leaves
something open. Each folder in `fixtures/` is a whole setup as Hermes has it, with what an
export makes of it and what an apply writes.
