# OpenClaw

This plugin lets Keela export, plan, apply, and remove a setup of
[OpenClaw](https://docs.openclaw.ai), for one person. A setup names it as `openclaw`.

Read [its page in the handbook](../../keela-handbook/targets/openclaw.md) for how to get it,
what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-openclaw
```

Its rules come from the documentation of OpenClaw, and from the program itself where that
leaves something open. Each folder in `fixtures/` is a whole setup as OpenClaw has it, with
what an export makes of it and what an apply writes.
