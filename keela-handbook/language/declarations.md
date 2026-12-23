# Declarations

A file holds declarations and nothing else. What a program does stands in its functions.

## Files

```ebnf
file = { item new-line }
item = import | [ "pub" ] ( constant | function | record | enum | block )
```

The order of declarations has no meaning. With `pub`, other files can use one.

```keela
pub fn greet(person: String) {
  print("Hello {person}")
}

const nobody = "you"
```

```keela fails
print("Hello")
```

```text
1:1: expected a declaration, found `print`. Statements go inside `fn main() { ... }`
```

## Imports

An import names a file or something in it, by its path from the folder of the project. A dot
stands for each folder. [Files And Projects](modules.md) has the rules. A path can also begin with the name of
[another repository](modules.md#another-repository), which a block brings in.

```ebnf
import = "use" name { "." name } [ "." type-name ]
```

```keela
use team.reviewer
use team.prompts.review_style
use team.results.Report
```

```keela fails
pub use team.reviewer
```

```text
1:1: `pub` cannot stand before `use`. Others import it from its own file
```

## Constants

A constant never changes. Its type can be left out when the value shows it.

```ebnf
constant = "const" name [ ":" type ] "=" expression
```

```keela
const rounds = 3
pub const reviewers: List<Agent> = []
```

```keela fails
var rounds = 3
```

```text
1:1: nothing at the top of a file can change, so `var` stands only in functions. Write `const`
```

## Types

A colon always comes before a type, and never before a value. Some types take others.

```ebnf
type = type-name [ "<" type { "," type } ">" ]
```

```keela
const owners: Map<String, List<String>> = {}
const deputy: Option<String> = none
```

## Records

A record is a type with named fields. A field with a default can be left out.

```ebnf
record = "record" type-name "{" { slot separator } "}"
slot = name ":" type [ "=" expression ]
```

```keela
record Report {
  summary: String
  risk: Risk = Risk.low
  files: List<String> = []
}

record Point { x: Int, y: Int }
```

```keela fails
record Report {
  summary
  risk = Risk.low
}
```

```text
2:10: expected `:`, found a new line. Give it a type, as in `summary: String`
3:8: expected `:`, found `=`. Give it a type, as in `risk: String`
```

## Enums

An enum is a type with a fixed set of values.

```ebnf
enum = "enum" type-name "{" { name separator } "}"
```

```keela
enum Risk { low, medium, high }

enum Decision {
  approve
  request_changes
}
```

```keela fails
enum Risk { Low, high }
```

```text
1:13: only types start with a capital letter, and `Low` is a value of an enum. Write `low`
```

## Functions

A function names the type of each parameter, and of what it returns if it returns something.
A parameter with a default can be left out by whoever calls it.

```ebnf
function = "fn" name "(" [ slot { "," slot } ] ")" [ "->" type ] body
```

```keela
fn main(base: String = "main", rounds: Int = 3) {
  print("{base}, {rounds}")
}

fn double(number: Int) -> Int {
  return number * 2
}
```

```keela fails
fn double(number) -> Int { return number * 2 }
```

```text
1:17: expected `:`, found `)`. Give it a type, as in `number: String`
```

## Blocks

A block describes one thing by its fields. The word before it says what kind of thing it is,
and a name follows when others refer to it. Keela knows the kinds, so a new one needs no new
grammar.

```ebnf
block = name [ label ] fields
label = name | string
fields = "{" { field separator } "}"
field = field-name "=" expression | block
field-name = name | keyword
keyword = "and" | "as" | "..." | "with"
```

```keela
allow {
  read = ["notes"]
}

import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

pub agent reviewer {
  description = "Reviews a change before it is merged"
  tools = [read, search]
  targets = [claude_code, codex]

  codex {
    sandbox = "read-only"
  }
}
```

```keela fails
agent Reviewer { model = "fast" }
agent code-reviewer { model = "fast" }
```

```text
1:7: only types start with a capital letter, and `Reviewer` is the name of a block. Write `reviewer`
2:11: expected `{`, found `-`. Write `code_...`, or put the whole name in quotes
```

```keela fails
agent reviewer {
  mcp Linear { command = "linear" }
}

let rounds = 3
```

```text
2:7: only types start with a capital letter, and `Linear` is the name of a block. Write `linear`
5:1: expected a declaration, found `let`. Statements go inside `fn main() { ... }`
```

```keela fails
agent reviewer {
  budget: 2.usd
  tools = [read
  timeout = 10.minutes
}
```

```text
2:9: a colon comes before a type, and `budget` takes a value. Write `budget = ...`
4:3: expected `,` or `]`, found `timeout`
```

## Several Errors

One run reports every mistake in a file, up to 100. After each one, reading goes on with the next
line that is not a part of it.

```keela fails
fn first() {
  const a = 1 +
  const b = )
  print("a" "b")
}

fn second( {
  print("fine")
}

record Third {
  one: String
  two String
}

fn fourth() {
  if true {
    print("one")

fn fifth() {}
}
```

```text
2:16: expected a value, found a new line
3:13: expected a value, found `)`
4:13: expected `,` or `)`, found a string
7:12: expected a parameter, found `{`
13:7: expected `:`, found `String`. Give it a type, as in `two: String`
17:11: this `{` is never closed. Add the missing `}`
21:1: this `}` closes nothing. Remove it
```
