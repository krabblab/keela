# Claude Code

This plugin lets Keela export, plan, apply, and remove a setup of [Claude
Code](https://code.claude.com/docs), for one project or for you. A setup names it as
`claude_code`.

Read [its page in the handbook](../../keela-handbook/targets/claude-code.md) for how to get
it, what a setup can say, and what it cannot.

## Development And Verification

```sh
cargo test --locked -p keela-plugin-claude-code
```

Its rules come from the documentation of Claude Code. Each folder in `fixtures/` is a whole
setup as Claude Code has it, with what an export makes of it and what an apply writes.
