# Evaluation

What a program does when it runs. `keela run` checks a program, compiles it, and begins with
`fn main()`. A block that is marked with `runs` prints exactly what stands below it.

```keela runs
fn main() {
  print("Hello")
}
```

```text
Hello
```

## Order

Statements run from top to bottom, and an expression from left to right. `and`, `or`, `else`, `if`, and
`match` only work out what they need.

```keela runs
fn look(name: String, found: Bool) -> Bool {
  print(name)
  return found
}

fn main() {
  const both = look("first", false) and look("second", true)
  const one = look("third", true) or look("fourth", true)

  print("{both} {one}")
}
```

```text
first
third
false true
```

## Constants And Defaults

What stands at the top of a file is worked out before `main` begins, once, and each constant after
the ones that it needs. The default of a parameter or a field is worked out when somebody leaves the
value out.

None of this can reach outside of the program: no output, no files, no network, no environment, no
clock, and no agent. So the same source always gives the same setup, on every machine, and looking at
the setup of a stranger is safe.

```keela runs
const limit = 2 * step
const step = 5

fn show(number: Int = limit + 1) { print("{number}") }

fn main() {
  show()
  show(1)
}
```

```text
11
1
```

```keela rejected
fn greet(name: String) -> String {
  print("Hello {name}")
  return name
}

const now = greet("ada")
```

```text
6:13: `greet` uses `print`, and this is worked out before anything runs. Do this in `main`, or in a function that it calls
```

`keela check` works the constants out too, so a mistake in one shows before anybody runs the program.
All of them together get 200 million steps and 256 MB. A step is about one instruction of the
processor, and making a text, a list, or a record takes many.

```keela rejected
const people = 0
const share = 100 / people
```

```text
2:15: this divides by zero. Look for a zero before this, with `if`
```

```keela rejected
fn count() -> Int {
  var number = 0

  while true { number = (number + 1) % 10 }
}

const never = count()
```

```text
4:26: working this out takes too many steps. Look for a loop without an end, or do less here
```

## Numbers

A result is right or the program ends: nothing is rounded or cut without a word. A `Decimal` has up to
28 digits, all of which can stand behind the dot, and is exact, so tenths and cents add up. Only a
division is rounded, in the last digit, when its result needs more than those. A `Decimal` in a text has a dot and no zeros at its end.

```keela runs
fn main() {
  print("{0.1 + 0.2} {1.50 * 2.0} {1.0 / 3.0}")
  print("{7 / 2} {-7 / 2} {-7 % 2}")
  print("{2.5.round()} {(-2.5).round()}")
}
```

```text
0.3 3.0 0.3333333333333333333333333333
3 -3 -1
3 -3
```

```keela runs
fn double(number: Int) -> Int { return number * 2 }

fn main() {
  print("{double(4611686018427387903)}")
  print("{double(4611686018427387904)}")
}
```

```text
9223372036854775806
main.keela:1:40: this number is too large for its type. Use smaller numbers
```

## Text

A character is a Unicode character, whatever number of bytes it takes. Splitting by `""` gives each
of them, and replacing `""` changes nothing.

```keela runs
fn main() {
  print("{"Größe".length()} {"Größe".upper()}")
  print("abc".split("").join("-"))
  print("abc".replace("", "x"))
  print("{"12".int() else 0} {"1_2".int() else 0} {"0.50".decimal() else 0.0}")
}
```

```text
5 GRÖSSE
a-b-c
abc
12 0 0.5
```

## Lists And Maps

A map is in the order of its keys, whatever order they came in. Values are never changed, so two names
for one list never surprise each other. Adding to the end of a list and changing a map do not copy
the rest.

```keela runs
fn main() {
  const ages = { "eve" = 30, "ada" = 36 }
  const more = ages.set("bob", 25)

  print("{ages.keys().join(" ")}, {more.keys().join(" ")}")

  var numbers = [1, 2]
  const before = numbers

  numbers = numbers.add(3)

  print("{before.length()} {numbers.length()}")
}
```

```text
ada eve, ada bob eve
2 3
```

## Loops

A `for` that gives values makes a list of them. A round that ends with `continue` adds none.

```keela runs
fn main() {
  const odd = for number in 1 to 7 {
    if number % 2 == 0 { continue }

    "{number}"
  }

  print(odd.join(" "))
}
```

```text
1 3 5 7
```

The rounds of a `parallel for` run at the same time, as many as fit the machine, and at most 4 of them wait for an agent. What they give comes
in the order of the items, and what they print in any order. When several rounds end the program, the first
one in the order of the items says why.

```keela runs
fn square(number: Int) -> Int { return number * number }

fn main() {
  const squares = parallel for number in 1 to 5 { square(number) }

  print(squares.map(number => "{number}").join(" "))
}
```

```text
1 4 9 16 25
```

## The End Of A Program

A program ends well when `main` ends. It ends with an error, and with exit code 1, when `main` passes a
failure on, when a number has no place in its type or is divided by zero, and when the program needs too
much memory. The error says where that was.

```keela runs
fn share(people: Int) -> Result<Int> {
  if people == 0 { return failed("Nobody is there") }

  return ok(100 / people)
}

fn main() {
  print("{share(4)?}")
  print("{share(0)?}")
}
```

```text
25
main.keela:2:27: Nobody is there
```

## Memory

Memory that a program no longer needs is freed by itself. The values of one program can take 1000 MB
at the same time, and `keela run --memory` changes that. At most 10,000 values can be inside of each other, and
some ten thousand calls can wait for each other.

```keela runs
fn last(number: Int) -> Int { return last(number + 1) + 1 }

fn main() {
  print("{last(1)}")
}
```

```text
main.keela:1:38: too many functions wait for each other here. Look for a function that calls itself without an end, or use a loop
```
