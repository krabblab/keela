# Expressions

An expression gives a value. The parts further down in this chapter hold their values more
tightly.

## Falling Back

After a call that can fail, or a value that can be missing, `else` says what to do instead: a
value, or statements that can use the error under a name of their own choice.

```ebnf
expression = operation [ "else" ( [ name ] body | expression ) ]
```

```keela statements
const notes = read("notes.md") else ""
const owner = owners.get(path) else default_owner else "nobody"

const report = ask reviewer "Review this branch" as Report else error {
  print("No review: {error}")
  return
}
```

```keela statements fails
const notes = read("notes.md") else return
```

```text
1:37: expected a value, found `return`. Put statements between braces, as in `{ return }`
```

After `else` and after `=>`, a brace always begins statements, and a name before it is that of
the error. A map stands in parentheses there, and so does a fallback right before a body.

```keela statements
const headers = find("headers") else ({ "Accept" = "text/plain" })

for issue in (find("issues") else known) {
  print(issue.title)
}
```

```keela statements fails
const headers = find("headers") else { "Accept" = "text/plain" }

for issue in find("issues") else known {
  print(issue.title)
}
```

```text
1:40: these braces hold statements, not a map. Put the map in parentheses
5:2: expected `{`, found a new line. A name between `else` and `{` is that of the error. Put a fallback that is a value in parentheses
```

## Operators

From loose to tight: `or`, `and`, `not`, comparisons, `to`, then `+` and `-`, then `*`, `/`, and
`%`, and last the sign of a number. Operators of the same strength go from left to right.

```ebnf
operation = conjunction { "or" conjunction }
conjunction = negation { "and" negation }
negation = "not" negation | comparison
comparison = range [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) range ]
range = sum [ "to" sum ]
sum = product { ( "+" | "-" ) product }
product = signed { ( "*" | "/" | "%" ) signed }
signed = "-" signed | attached
```

```keela statements
const fine = ready and not late or rounds * 2 + 1 <= limit
const below = -5 + -limit
const numbers = 1 to count - 1
```

```keela statements fails
const fine = 1 < round < 5
const odd = 1 to 3 to 5
const same = ready == not late
```

```text
1:24: `<` cannot follow another one. Join two comparisons with `and`
2:20: `to` cannot follow another one. A range has one start and one end
3:23: `not` cannot follow this operator. Put `not` and its value in parentheses
```

## Attached Parts

Fields, calls, and the rest follow a value directly and hold it most tightly. An opening
parenthesis stands on the same line as what it calls.

```ebnf
attached = value { attachment }
attachment = member | "?" | "as" type | "with" fields
member = "." field-name | "(" [ expression { "," expression } ] ")"
```

```keela statements
const title = issues.first().title
const text = read("notes.md")?
const report = parse(text) as Report?
const frugal = reviewer with { budget = 1.usd }
```

| Written | Means |
| --- | --- |
| `value?` | When this failed, the function returns the failure, and otherwise it is the value |
| `value as Type` | The value, checked against a type, which can fail |
| `value with { ... }` | A copy with some fields changed |

```keela statements fails
const first = issues[0]
print "Hello"
```

```text
1:21: brackets only make lists. Take one item with `.get(0)`
2:7: expected a new line or `}`, found a string. Give values to a function in parentheses, as in `print(...)`
```

## Values

```ebnf
value = name | type-name | number | string | "true" | "false" | "none" | list | map | record-value
      | named-block | lambda | ask | if | match | for | "(" expression ")"
list = "[" [ expression { "," expression } ] "]"
map = "{" { string "=" expression separator } "}"
record-value = type-name fields
named-block = name label fields
```

The brace of a record or a block stands on the same line as its name. `none` stands for a value
that is missing. A map has keys in quotes, and a record has names.

```keela
const targets = [claude_code, codex]
const headers = { "Accept" = "text/plain", "X-{team}" = "1" }
const empty = {}
const report = Report { summary = "Fine", risk = Risk.low }
const helper = agent "{language}-reviewer" { model = "fast" }
const deputy = none
const share = (1 + 2) * 3
```

```keela fails
const headers = { accept = "text/plain" }
```

```text
1:19: expected the key of a map in quotes, found `accept`. Write `"key" = value`, or the name of a record before the brace
```

## Small Functions

A function without a name takes its parameters before `=>`. Its value is the expression after
it, or what its body returns.

```ebnf
lambda = ( name | "(" [ name { "," name } ] ")" ) "=>" ( body | expression )
```

```keela statements
const titles = issues.filter(issue => issue.open).map(issue => issue.title)
const total = numbers.fold(0, (sum, number) => sum + number)

const names = people.map(person => {
  print(person.name)
  return person.name
})
```

## Asking An Agent

`ask` hands work to an agent. The agent comes first and then the prompt. What follows is about
the answer: `as` gives it a type, and `?` passes a failure on. An agent that is defined on the spot,
or a list in place of a prompt, stands in parentheses. [Permissions](permissions.md#agents) has who does the work, and how
long it can take.

```ebnf
ask = "ask" value { member } value { member }
```

```keela statements
const answer = ask reviewer "Review {branch}"?
const report = ask team.reviewer prompts.get("review") as Report?

if ask judge "Is this ready to merge?" { merge(branch) }
```

```keela statements fails
const answer = ask reviewer
  "Review {branch}"
```

```text
1:28: expected what to ask, found a new line. Write the agent and then the prompt, as in `ask reviewer "..."`
```

## Choosing With If

`if` runs a body when its condition holds. Used as a value, it gives the last line of the body
that ran.

```ebnf
if = "if" expression body [ "else" ( if | body ) ]
```

```keela statements
if risk == Risk.high {
  print("Look closely")
} else if files.length() > 20 {
  print("Take your time")
} else {
  print("Go ahead")
}

const label = if draft { "draft" } else { "ready" }
```

```keela statements fails
if risk = Risk.high {
  const reviewers = 2
  print("Look closely")
}

const label = if draft { "draft" } else "ready"
```

```text
1:9: `=` gives a value a name. Compare two values with `==`
6:41: expected `{` or `if`, found a string. Both sides of an `if` stand between braces
```

## Choosing With Match

`match` compares a value with patterns, from top to bottom, and takes the first one that fits.
Every possible value must have an arm. An arm takes one statement or a body.

```ebnf
match = "match" expression "{" { arm separator } "}"
arm = pattern { "or" pattern } "=>" ( body | statement )
pattern = "_" | name | name "(" pattern ")" | type-name "." name | "none" | "true" | "false"
        | [ "-" ] number | string
```

```keela statements
const next = match report.risk {
  Risk.low => "merge"
  Risk.medium or Risk.high => "ask a person"
}

match found {
  some(report) => print(report.summary)
  none => { print("Nothing") }
}

match rounds { -1 => return, 0 or 1 => print("few"), other => print("{other}") }

match name { "main" => print("no"), _ => print("yes") }
```

```keela statements fails
match name {
  "main-{rounds}" => print("no")
  > 3 => print("no")
  _ => print("yes")
}
```

```text
2:3: a pattern is fixed, so it cannot hold `{...}`. Compare the strings with `if` and `==`
3:3: expected a pattern, found `>`. Use `_` for everything else
```

## Repeating For Each

`for` runs its body once for each item. Used as a value, it gives a list with the last line of
each round. With `parallel`, the rounds run at the same time, and the list keeps the order of
the items. Nothing goes on after it has ended.

```ebnf
for = [ "parallel" ] "for" name "in" expression body
```

```keela statements
for file in files {
  print(file)
}

const reports = parallel for issue in issues {
  ask triager "Look into {issue.title}" as Report
}
```

```keela
pub const reviewers = for language in ["rust", "go"] {
  agent "{language}-reviewer" { instructions = "You review {language}." }
}
```

## Limits

Code can be at least 20 levels deep in braces, parentheses, and lists, and most of it far deeper.
One expression has at most 200 parts in a row, strings stand inside of strings at most 16 levels
deep, and a file holds at most 500,000 words and symbols. Nobody writes more by hand, and a file
that does could otherwise exhaust the memory of whoever reads it.
