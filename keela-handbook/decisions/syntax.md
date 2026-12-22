# How Keela Is Written

**Status:** accepted on 2026-12-22, for [issue #6](https://github.com/krabblab/keela/issues/6),
[issue #7](https://github.com/krabblab/keela/issues/7), and
[issue #8](https://github.com/krabblab/keela/issues/8).

## Context

One language has to do two jobs. It declares agents and their setups, where most files are lists
of fields that people read far more often than they write. And it scripts the work agents do,
where people expect something as direct as Python or a shell. Both can stand in one file, and
a script may even build the agents it declares.

People and models both write Keela, and both repair it from its errors. So each thing has one
way to write it, and a mistake should be recognizable where it was made.

## Decisions

The [language specification](../language/README.md) holds the full grammar. These are the
choices behind it that would be costly to change.

- **A field is `name = value`, and a colon always comes before a type.** Two meanings for the
  colon would be the first thing everyone gets wrong. It also lets a record give a field both a
  type and a default: `risk: Risk = Risk.low`.
- **A new line ends a statement, and indentation means nothing.** Semicolons are noise in a
  file full of fields. Meaning in the indentation breaks when code is pasted into a chat or
  written by a model. A statement goes on inside of parentheses and brackets, after an operator
  at the end of a line, and before a line that starts with a dot or `else`.
- **Types start with a capital letter, and everything else does not.** The parser relies on it:
  `Report { ... }` makes a record, while in `if ready { ... }` the brace opens the body. Without
  the rule, one of the two would need extra parentheses.
- **`const` never changes and `var` can.** There is no `let`, because other languages do not agree
  on what it means.
- **Kinds of blocks are not keywords.** `agent`, `skill`, `hook`, `mcp`, and `allow` are names that
  the type checker knows. New kinds need no new grammar, and `agent` stays free as the name
  of a variable.
- **`if`, `match`, and `for` give values, and functions use `return`.** Declaring five similar
  agents takes a `for` whose value is a list. A function still says `return`, so what it hands
  back is never an accident of its last line.
- **A failure is dealt with where it happens.** `?` passes it on, and `else` gives a replacement or
  runs statements. The same `else` covers a missing value, so there is one habit to learn.
- **`as` and `?` after an `ask` are about the answer.** `ask reviewer "..." as Report?` reads in the
  order in which it happens: ask, check the type, pass a failure on.
- **Every string can hold values, and `r"..."` keeps every character.** Prompts are mostly text
  with a few values in them. A mark for that would be forgotten, and `{name}` would silently
  reach an agent.

## Reading A File

- **The parser is written by hand**, without a generator or a parser library. Good errors and
  recovery depend on knowing what the person was doing, and it adds no dependency.
- **One run reports every mistake.** After an error, reading goes on with the next line outside
  of what the mistake opened. When a missing brace swallowed the rest of a file, the next
  declaration shows where it must have ended.
- **Everything is bounded:** the size of a file, its tokens, the depth of nesting, the length of a
  chain, and the number of errors. Reading takes time in proportion to the size. The deepest file that is accepted needs 256 KB of stack in an
  optimized build, and Windows gives a program one megabyte.

## Alternatives

- **YAML or TOML for setups, with a separate language for scripts.** Setups would be familiar,
  but could not compute anything, and every project that grew would mix two languages.
- **A library for Python or TypeScript.** It needs their runtimes, and evaluating a setup could
  do anything on the machine that evaluates it.
- **Meaning in the indentation, as in Python.** It is quiet to read, and fragile for text that
  models write and people paste.
- **A colon for fields, as in JSON.** It is familiar, and it would leave types without a sign of
  their own.

## What Would Reopen This

- People or models keep making the same mistake although the error explains it.
- The rule about capital letters gets in the way of names that agents or platforms require.
- Something in v0.1 cannot be written without a second meaning for a symbol.
