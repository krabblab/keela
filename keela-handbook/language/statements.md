# Statements

Statements stand between the braces of a function, and run from top to bottom.

## Bodies

```ebnf
body = "{" { statement separator } "}"
statement = binding | assignment | return | "break" | "continue" | while | expression
```

```keela
fn main() {
  const branch = "main"
  print(branch)
}
```

```keela statements fails
print("one") print("two")
```

```text
1:14: expected a new line or `}`, found `print`
```

## Values And Variables

`const` gives a value a name for good. `var` makes a variable, which can change.

```ebnf
binding = ( "const" | "var" ) name [ ":" type ] "=" expression
```

```keela statements
const limit: Int = 3
var round = 1
```

```keela statements fails
let round = 1
```

```text
1:1: `let` has no meaning in Keela. Write `const` for a value that never changes, or `var` for one that does
```

## Assignments

An assignment changes a variable, or a field of one. With `_` it ignores a result on purpose.

```ebnf
assignment = target "=" expression
target = name { "." field-name } | "_"
```

```keela statements
round = round + 1
report.summary = "Nothing to say"
_ = remove("draft.md")
```

```keela statements fails
next(round) = 2
round += 1
```

```text
1:1: only a variable or a field of one can change. Compare two values with `==`
2:7: `+=` has no meaning in Keela. Write the whole sum, as in `total = total + 1`
```

## Returning

`return` ends the function and hands a value to whoever called it. Every function that returns
something says so with `return`.

```ebnf
return = "return" [ expression ]
```

```keela
fn largest(a: Int, b: Int) -> Int {
  if a > b {
    return a
  }

  return b
}

fn stop_early(ready: Bool) {
  if not ready { return }

  print("ready")
}
```

## Repeating While

`while` repeats its body for as long as its condition holds. `break` leaves it, and
`continue` goes on with the next round.

```ebnf
while = "while" expression body
```

```keela statements
while round <= limit {
  round = round + 1

  if skipped(round) { continue }
  if done(round) { break }
}
```
