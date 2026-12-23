# The Keela Language

This is the specification of Keela. It grows together with the implementation, and every
example in it runs as a test: one that must fail shows the exact error.

| Chapter | Covers | State |
| --- | --- | --- |
| [Source And Tokens](tokens.md) | Lines, names, numbers, strings, comments | Works |
| [Declarations](declarations.md) | What a file holds: imports, constants, types, functions, blocks | Is read, not checked yet |
| [Statements](statements.md) | What a function does, step by step | Is read, not checked yet |
| [Expressions](expressions.md) | Values, operators, choices, repetition | Is read, not checked yet |

Chapters on types, evaluation, permissions, and modules arrive with the parts of the compiler
that make them true. Until then, an example here shows only how something is written.

The reasons behind the main choices are in [How Keela Is Written](../decisions/syntax.md).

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
