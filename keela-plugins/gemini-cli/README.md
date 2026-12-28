# Gemini CLI

This plugin lets Keela export, plan, apply, and remove a setup of [Gemini
CLI](https://geminicli.com/docs), for one project or for you. A setup names it as
`gemini_cli`.

Read [its page in the handbook](../../keela-handbook/targets/gemini-cli.md) for how to get
it, what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-gemini-cli
```

Its rules come from the documentation of Gemini CLI, and from its source where that leaves
something open. Each folder in `fixtures/` is a whole setup as Gemini CLI has it, with what
an export makes of it and what an apply writes.
