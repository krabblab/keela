# Pi

This plugin lets Keela export, plan, apply, and remove a setup of
[Pi](https://docs.earendil.com/pi/latest), for one project or for you. A setup names it as
`pi`.

Read [its page in the handbook](../../keela-handbook/targets/pi.md) for how to get it, what
a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-pi
```

Its rules come from the documentation of Pi, and from its source where that leaves something
open. Each folder in `fixtures/` is a whole setup as Pi has it, with what an export makes of
it and what an apply writes.
