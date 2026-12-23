# How Keela Holds Values

**Status:** accepted on 2026-12-23, for [issue #14](https://github.com/krabblab/keela/issues/14) to
[issue #16](https://github.com/krabblab/keela/issues/16).

## Context

A person who writes a script should not think about memory, and a script that waits for agents can run for
hours. Checking a stranger's setup must stay within limits, whatever it holds. And a constant has to
have the same value in `keela check`, in `keela plan`, and in the program that somebody runs.

## Decisions

The [chapter on evaluation](../language/evaluation.md) holds the rules. These are the choices behind them.

- **There is one way to run code.** Constants are worked out by the same compiled code as programs, with
  a limit on steps and memory around it. A second, simpler interpreter would need every rule twice, and
  the two would differ one day.
- **Numbers, `Bool`, and enums stay in WebAssembly, and the runtime holds everything else.** The program
  only has references to texts, lists, maps, and records. All that works with them is ordinary Rust code
  with tests of its own.
- **Whoever holds a value is counted, and a value goes with the last one.** Counting misses values that
  hold each other in a circle. Keela has none, because a value never changes and can only hold what was
  there before it. Lists that share their memory keep this rule by the depth of what they hold.
- **The limit counts values, and not what the system gives the process.** So it is the same on every
  machine, and the error names the line that asked for too much instead of ending with a kill by the
  system.
- **Lists share their memory while they grow.** Adding to the end writes behind the items that are there, and a
  list only shows its own. A loop that fills a list takes time in proportion to it.
- **A map is a balanced tree in the order of its keys.** A change shares all but a few parts with the map before, and
  going through a map never depends on chance. It is slower than a hash map for a single question.
- **A `Decimal` is exact, with up to 28 digits.** Budgets are money, and binary fractions cannot hold a cent. A
  result that needs more digits ends the program, except for a division.
  It is slower than what the processor offers.
- **A number that is too large ends the program.** A wrong number would travel on unseen.

## Measurements

On one core of an ARM server, with the release build:

| Program | Time | Memory Of The Process |
| --- | --- | --- |
| 3 million rounds that make a record, a text, and a list each | 6.2 s | 34 MB from the first round to the last |
| The same with `--memory 50` | 6.2 s | 34 MB |
| `fib(38)`, which is 126 million calls | 0.4 s | 14 MB |
| A list of a million numbers, added one by one, and a map of 200,000 entries | 1.4 s | 120 MB |

Making a value that the runtime holds costs about 0.2 microseconds or more, and most of that is the reference
from WebAssembly to it. So the parts of a list, a text, and a record are handed over without one.

## Alternatives

- **Memory inside of WebAssembly, with an allocator and a collector of our own.** It would avoid the
  cost of references. It is also the most work and the easiest place for mistakes that damage data.
- **The structures that WebAssembly itself can collect.** They fit well, and the engine marks its support
  for them as young. They could replace the references later without a change to the language.
- **Never freeing anything.** It is enough for a short script, and not for one that runs all night.

## What Would Reopen This

- A real script spends most of its time on making values.
- The engine drops references to values of the host, or makes them much slower.
- Values that can change arrive, and with them circles.
