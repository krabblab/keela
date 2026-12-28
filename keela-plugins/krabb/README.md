# Krabb

This plugin lets Keela export, plan, apply, and remove a setup of
[Krabb](https://github.com/krabblab/krabb), for one project or for you. A setup names it as
`krabb`.

Read [its page in the handbook](../../keela-handbook/targets/krabb.md) for how to get it,
what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-krabb
```

Its rules come from the documentation of Krabb, and from its source where that leaves
something open. Each folder in `fixtures/` is a whole setup as Krabb has it, with what an
export makes of it and what an apply writes.
