# The Keela Language

This is the specification of Keela. It grows together with the implementation, and every
example in it runs as a test: one that must fail shows the exact error.

| Chapter | Covers | State |
| --- | --- | --- |
| [Source And Tokens](tokens.md) | Lines, names, numbers, strings, comments | Works |
| [Declarations](declarations.md) | What a file holds: imports, constants, types, functions, blocks | Is read and checked |
| [Statements](statements.md) | What a function does, step by step | Is read and checked |
| [Expressions](expressions.md) | Values, operators, choices, repetition | Is read and checked |
| [Types](types.md) | What a value can be, failures, and what is refused | Works |
| [Files And Projects](modules.md) | How files use each other, and other repositories | Works |
| [Evaluation](evaluation.md) | What a program does when it runs | Works, except for `ask` with `as` |
| [Setups](setups.md) | Agents, skills, hooks, MCP servers, secrets, and what a target lacks | Is checked. No target takes one yet |
| [Permissions](permissions.md) | What a program may do outside of itself, and how it uses files, commands, and HTTP | Works |

`keela check` finds the mistakes that these chapters describe, `keela fmt` lays out a file, and
`keela run` runs a program. `ask` gives a text. With `as`, it always gives a failure until the part of the runtime that it needs is there. The examples on declarations, statements, and expressions show how something is
written, so they use names that they do not declare.

The reasons behind the main choices are in [How Keela Is Written](../decisions/syntax.md),
[How Keela Checks Types](../decisions/types.md), [How Keela Holds Values](../decisions/memory.md), and
[How Keela Gives Permissions](../decisions/permissions.md).

## Reading The Grammar

Each rule comes in this notation, next to its examples:

| Written | Means |
| --- | --- |
| `"if"` or `'"'` | Exactly these characters |
| `a b` | One after the other |
| `a \| b` | One of them |
| `[ a ]` | Once or not at all |
| `{ a }` | Any number of times, or not at all |
| `( a )` | Together |

Three words need no rule of their own:

- A `character` is any one that the rule does not name otherwise.
- A `new-line` ends a line.
- A `separator` is a new line or a comma. The last entry before a closing brace needs none.

A list between parentheses, brackets, or `<` and `>` may end with a comma.

A block marked as statements stands inside of a function.
