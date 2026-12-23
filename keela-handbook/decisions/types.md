# How Keela Checks Types

**Status:** accepted on 2026-12-22, for [issue #9](https://github.com/krabblab/keela/issues/9) to
[issue #13](https://github.com/krabblab/keela/issues/13).

## Context

A setup must not fail halfway through an apply, and a script must not fail after an agent has worked
for an hour. So every mistake that can be found without running is found first. People and models
repair code from the errors, which makes their text a part of the language.

## Decisions

The [chapter on types](../language/types.md) holds the rules. These are the choices behind them.

- **Functions and records name their types, and values show theirs.** An error then stays inside of
  one function. When everything is inferred, a mistake in one place is reported in another.
- **What is expected goes from the outside in.** `none`, `[]`, and `item => ...` get their type from
  where they stand. Where nothing says it, the error asks for the type instead of guessing.
- **`ok(...)`, `failed(...)`, and `some(...)` are written out.** Keela could wrap a value by itself, but
  then the same words would appear in a `match` and nowhere else.
- **`main` needs no `Result` to use `?`.** A failure there ends the program with its message, which is
  what a script wants.
- **A failure is hard to lose.** A result that is not used is an error, also when it has a name that
  nobody reads, is given to a function that ignores it, or is inside of a list. Records and constants
  at the top of a file hold none, because nobody could tell whether those were looked at. Two gaps
  stay: a variable that gets a new result before the old one was read, and the single items of a list
  that was only counted.
- **A name means one thing.** A local name cannot repeat one from around it or from the top of the
  file. It costs a rename now and then, and no reader has to work out which one is meant.
- **`Int` and `Decimal` never mix by themselves.** The conversion is short, and it shows where a
  fraction gets lost.
- **Each unit is a type, and each currency too.** One type for all money would find two currencies only
  when the program runs. The currencies are those that agents and their users pay in today, and another one is
  a line in a table. There is no rate and no rounding to cents, because a call to a model costs less than one.
- **A unit is written like a field.** `5.usd` needs no new grammar, and works for a number in a variable too.
  Dividing by one unit is the way back, so there is one conversion to learn.
- **`Any` accepts everything and gives nothing.** Data from outside has to pass `as` before it can be
  used, so the one hole in the checks has a mark in the source.
- **What runs at the same time cannot change what is around it, or leave.** `parallel for` gives a list
  instead, so there is nothing to lock. `return` and `?` would have to stop the other rounds in the
  middle of their work.
- **A path begins at the folder of the main file.** There is no project file to write or to keep
  correct. A path that could mean both a file and something in one is an error.

## Checking A Stranger's Files

- **Everything is bounded:** the files of a project and their size, the length of names, the depth of
  types, the parameters of a function, and the number of errors. Time grows in proportion to the source, and tests hold
  files with 20,000 lines that are built to be slow.
- **Chains of any length need no deep stack.** Constants and records can depend on each other in long
  rows, so their order is found without recursion.
- **Nothing outside of the project is read,** also when a link leads there.

## Alternatives

- **Inference for whole programs, as in ML.** It saves some types, and its errors are the hardest to
  understand.
- **Types that are optional, as in Python.** A mistake would then wait in the part without them.
- **Exceptions.** Nothing in the source would show what can fail.

## What Would Reopen This

- People keep renaming things only because a name is taken at the top of the file.
- Writing `ok(...)` turns out to be the most common mistake of models although the error names it.
- Real setups need types that take others, which only the language can declare now.
