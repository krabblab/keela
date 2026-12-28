# OpenCode

This plugin lets Keela export, plan, apply, and remove a setup of
[OpenCode](https://opencode.ai/docs), for one project or for you. A setup names it as
`opencode`.

Read [its page in the handbook](../../keela-handbook/targets/opencode.md) for how to get it,
what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-opencode
```

Its rules come from the documentation of OpenCode, and from its source where that leaves
something open. Each folder in `fixtures/` is a whole setup as OpenCode has it, with what an
export makes of it and what an apply writes.
