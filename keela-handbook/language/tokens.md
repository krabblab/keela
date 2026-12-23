# Source And Tokens

A Keela file is UTF-8 text of at most 4 MiB, and its name ends in `.keela`.

## Lines

A new line ends a statement, so there are no semicolons. How a line is indented never matters.

```keela statements
const name = "Pinch"
    print(name)
```

A statement goes on when it cannot be over yet: inside of parentheses and brackets, after an
operator at the end of a line, and before the body or the value that it still needs.

```keela statements
const total = 1 +
  2

print(
  total,
)
```

A line that begins with a dot or with `else` belongs to the one before.

```keela statements
const titles = issues
  .filter(issue => issue.open)
  .map(issue => issue.title)

const text = read("notes.md")
  else "nothing yet"
```

Any other operator stands at the end of a line. Only a minus sign can begin one, because it can
belong to a number: the second line here is a value of its own.

```keela statements
print(total)
-1
```

```keela statements fails
const total = 1
  + 2
```

```text
2:3: a line cannot start with `+`. Put it at the end of the line before
```

```keela statements fails
print("done");
```

```text
1:14: `;` has no meaning in Keela. A new line ends a statement, so leave it out
```

## Comments

A comment starts with `//` and ends with its line.

```keela
// Who looks at each change.
const reviewers = 2 // At least.
```

## Names

A type starts with a capital letter, and everything else with a small one. This is a rule and
not a habit, because it shows where a type stands. A name has at most 100 letters.

```ebnf
name = small { small | capital | digit | "_" }
type-name = capital { small | capital | digit | "_" }
small = "a" | "b" | "c" | "..." | "z"
capital = "A" | "B" | "C" | "..." | "Z"
digit = "0" | "1" | "2" | "..." | "9"
```

```keela
const max_rounds = 3

record Report {
  summary: String
}
```

```keela fails
const Limit = 3
const MAX_ROUNDS = 3
const _hidden = 3
```

```text
1:7: only types start with a capital letter, and `Limit` is the name of a value. Write `limit`
2:7: only types start with a capital letter, and `MAX_ROUNDS` is the name of a value. Write `max_rounds`
3:7: a name starts with a letter. Leave out the `_` in front
```

```keela fails
const limit: int = 3
```

```text
1:14: types start with a capital letter, and `int` does not. Write `Int`
```

These words have a meaning of their own, so they name nothing: `and`, `as`, `ask`, `break`,
`const`, `continue`, `else`, `enum`, `false`, `fn`, `for`, `if`, `in`, `match`, `none`, `not`,
`or`, `parallel`, `pub`, `record`, `return`, `to`, `true`, `use`, `var`, `while`, `with`.

```keela fails
const match = 3
```

```text
1:7: `match` has a meaning of its own, so it cannot be the name of a value. Choose another name
```

A field is the exception, because nothing else can stand there.

```keela
const rule = Rule {
  match = "*.md"
}
```

## Numbers

Digits may be grouped with `_`. A number with a dot has digits on both sides of it.

```ebnf
number = digits [ "." digits ]
digits = digit { [ "_" ] digit }
```

```keela
const issues = 1_000
const share = 0.25
```

A unit follows after a dot, like a field. [Amounts](types.md#amounts) are what that makes.

```keela
const budget = 2.50.usd
const patience = 10.minutes
```

```keela fails
const patience = 10minutes
const issues = 1_000_
```

```text
1:18: `10minutes` is neither a number nor a name. Write units after a dot, as in `5.usd`
2:16: `1_000_` is neither a number nor a name. `_` stands only between two digits
```

## Strings

A string stands between double quotes, on one line. Braces put a value into it.

```ebnf
string = short-string | long-string | raw-string
short-string = '"' { character | escape | interpolation } '"'
interpolation = "{" expression "}"
escape = "\" ( "n" | "t" | "r" | '"' | "\" | "{" | "}" | unicode )
unicode = "u{" hexadecimal "}"
hexadecimal = ( digit | "a" | "..." | "f" ) { digit | "a" | "..." | "f" }
```

```keela statements
print("Review {branch} in {rounds + 1} rounds")
print("Hello {people.map(person => "{person.name}!").join(" ")}")
print("A quote \", a brace \{, a new line \n, and a crab \u{1f980}")
```

A string that never ends is over at the end of its line, and the next line is read as usual.

```keela statements fails
print("Hello)
print("Bye" "Bye")
```

```text
1:7: this string never ends. Close it with `"`, or start it with `"""` to write several lines
2:13: expected `,` or `)`, found a string
```

```keela statements fails
const path = "C:\krabb"
```

```text
1:17: `\k` is not an escape. Use one of \n \t \r \" \\ \{ \} \u{...}, or start the string with `r"` to keep every character
```

```keela statements fails
print("{}")
print("}")
```

```text
1:9: expected a value between the braces, found `}`. Write `\{` for the character itself
2:8: this `}` closes nothing in the string. Write `\}` for the character itself
```

## Long And Raw Strings

A long string stands between three quotes, each on a line of its own. The closing quotes say
how far every line is indented, and that much is left out. A line that is indented less loses
only what it has.

```ebnf
long-string = '"""' new-line { character | escape | interpolation } '"""'
raw-string = "r" ( '"' { character } '"' | '"""' new-line { character } '"""' )
```

```keela
const instructions = """
  You review changes to {project}.

    - Name the line.
  """
```

```keela fails
const instructions = """You review changes.
  """
```

```text
1:22: a long string starts on the line after its quotes. Add a new line after `"""`
```

```keela fails
const instructions = """
  You review changes."""
```

```text
2:22: the closing quotes of a long string stand on a line of their own. Add a new line before `"""`
```

A long string does not stand inside the braces of another one.

After an `r`, a string keeps every character: a brace is a brace, and a backslash too.

```keela
const pattern = r"\d{4}"

const script = r"""
  echo "${HOME}"
  """
```

## Other Characters

Characters that other languages use are read as what they mean there, so the rest of the line is
still checked.

Keela itself uses the letters `a` to `z`, digits, and the symbols of these chapters.

```keela statements fails
if ready && !late { print('now') }
```

```text
1:10: `&&` has no meaning in Keela. Write `and`
1:13: `!` has no meaning in Keela. Write `not`
1:27: `'` has no meaning in Keela. Strings start and end with `"`
```

```keela statements fails
# Not a comment.
print(100 @ 3)
```

```text
1:1: `#` has no meaning in Keela. A comment starts with `//`
2:11: `@` has no meaning in Keela. Outside of strings, use the letters a to z, digits, and `_`
```

```keela fails
const größe = 3
```

```text
1:7: `größe` has letters that names do not use. Write it with the letters a to z, digits, and `_`
```
