# Types

Every value has a type, and Keela checks all of them before anything runs. A mistake in the last
line of a program is found before its first line does something.

Functions, records, and empty values name their types. Everywhere else the value shows it.

## Basic Types

| Type | Holds |
| --- | --- |
| `String` | Text |
| `Int` | A whole number of 64 bits |
| `Decimal` | A number with a fraction |
| `Bool` | `true` or `false` |

The names of all types, and `some`, `ok`, and `failed`, belong to the language. Nothing else can have them.

| Call | Takes | Gives |
| --- | --- | --- |
| `text.length()` | | How many characters it has |
| `text.contains(part)` `starts_with` `ends_with` | A `String` | A `Bool` |
| `text.split(mark)` | A `String` | The `List<String>` between the marks |
| `text.lines()` | | A `List<String>` |
| `text.trim()` `lower` `upper` | | The changed `String` |
| `text.replace(old, new)` | Two `String`s | The `String` with every `old` replaced |
| `text.int()` | | An `Option<Int>`, which is `none` when it is no whole number |
| `text.decimal()` | | An `Option<Decimal>` |
| `count.decimal()` | | The `Int` as a `Decimal` |
| `share.round()` | | The nearest `Int`, and the one further from zero for a half |

```keela
const name = "keela"
const loud = name.upper()
const long = name.length() > 20
const share: Decimal = 0.5
```

```keela rejected
const name: String = 5
const count: Int = "5"
const share: Decimal = 1
const big = 9223372036854775808
const loud = name.uppercase()
```

```text
1:22: expected a String, found an Int. Put it into a string, as in `"{...}"`
2:20: expected an Int, found a String. Read a number from it, as in `.int() else 0`
3:24: expected a Decimal, found an Int. Write `1.0`
4:13: an Int goes from -9223372036854775808 to 9223372036854775807. Write a smaller number, or a Decimal with a dot
5:19: a String has no function `uppercase`. Write `.upper()`
```

## Numbers

Both sides of a calculation have the same type, and so has the result. Dividing two `Int`s leaves
out the rest, which `%` gives. A result that is too large for its type is a failure of the program,
and never a wrong number.

```keela statements
const pages = 95 / 10 + 1
const rest = 95 % 10
const average = 95.decimal() / 10.0
```

```keela statements rejected
const half = 5 * 0.5
const name = "kee" + "la"
const both = 1 < "2"
```

```text
1:14: this multiplies an Int and a Decimal. Write `5.0`
2:14: this adds numbers, and here is a String. Put strings together in one, as in `"{first}{second}"`
3:18: this compares numbers, and here is a String. Read a number from it with `.int()` or `.decimal()`
```

## Amounts

A number with a unit is an amount. Durations, tokens, and each currency have a type of their own, so a
budget cannot be confused with a timeout, and a price keeps its currency.

| Type | Units | Shown as |
| --- | --- | --- |
| `Duration` | `milliseconds` `seconds` `minutes` `hours` `days` | `90 seconds` |
| `Tokens` | `tokens` | `200000 tokens` |
| `Usd` | `usd` | `2.50 USD` |
| `Eur` | `eur` | `2.50 EUR` |
| `Gbp` | `gbp` | `2.50 GBP` |

A unit follows any `Int` or `Decimal`, also one that a name holds. Tokens are counted, so they take only an
`Int`. A day has 24 hours, and a duration is shown in the longest unit that makes it a whole number.

Amounts are decimals and never binary fractions. They have up to 12 digits behind the dot, and what a number
makes of them is rounded there: a third of 10 USD is 3.333333333333 USD.

| Calculation | Gives |
| --- | --- |
| Two amounts of one type with `+`, `-`, or `%` | An amount of that type |
| An amount with `*` and a number, or `/` by one | An amount of that type |
| Two amounts of one type with `/` | A `Decimal`: how many times the second fits |
| Two amounts of one type compared | A `Bool` |

Only an `Int` multiplies or divides `Tokens`, and dividing them leaves out the rest.

```keela statements
const patience = 1.5.minutes
const rounds = 3
const total = patience * rounds + 30.seconds
const minutes = total / 1.minutes

const budget: Usd = 5.usd
const each = budget / 4
const fine = each < 2.usd
```

An amount becomes a plain number when it is divided by one unit, and another currency when that number
gets another unit. Keela knows no rates, so the program says which one it uses.

```keela statements
const price = 2.50.usd
const rate = 0.92
const here = (price / 1.usd * rate).eur
```

```keela statements rejected
const mixed = 5.usd + 10.minutes
const money = 5.usd + 5.eur
const plain = 10.minutes + 5
const square = 2.hours * 2.hours
const half = 1_000.tokens * 0.5
const timeout: Duration = 30
const wrong = 10.minuts
const short = 10.min
```

```text
1:23: this adds a Usd and a Duration. Use two amounts of one kind
2:23: this adds a Usd and a Eur. Change one into the other first, as in `(price / 1.eur * rate).usd`
3:28: this adds a Duration and an Int. Give it a unit, as in `5.minutes`
4:26: this multiplies a Duration and a Duration. Multiply an amount by a number
5:29: this multiplies Tokens and a Decimal. Tokens are counted, so use an Int
6:27: expected a Duration, found an Int. Give it a unit, as in `30.minutes`
7:18: an Int has no field or unit `minuts`. Did you mean `minutes`?
8:18: an Int has no field or unit `min`. Write `minutes`
```

Data from outside holds plain numbers, and nothing in it says which unit they are in. So `as` reads a
number, and the program gives it the unit.

```keela rejected
record Report { took: Duration }

fn main() {
  const data: Any = 5
  const report = data as Report?
}
```

```text
5:26: a Report cannot be read from data. Ask for strings, numbers, enums, and records of them
```

## Values In Text

A string can hold strings, numbers, amounts, a `Bool`, values of an enum, and errors.

```keela statements
const rounds = 3
print("Round {rounds} of {rounds + 1}")
```

```keela statements rejected
const names = ["ada", "bob"]
print("Hello {names}")
print("Hello {names.first()}")
print("Hello {nmaes.length()}")
```

```text
2:15: a List<String> cannot stand in a text. Put its items together with `.join(", ")`
3:15: an Option<String> cannot stand in a text. Say what to show when it is missing: `else "nothing"`
4:15: there is no `nmaes` here. Did you mean `names`?
```

## Lists And Maps

All items of a list have one type, and so have all values of a map. The keys of a map are strings.
Neither ever changes: what adds something gives a new one.

| Call | Takes | Gives |
| --- | --- | --- |
| `list.length()` | | How many items it has |
| `list.get(place)` | An `Int`, where the first item is at 0 | An `Option<T>` |
| `list.first()` `last` | | An `Option<T>` |
| `list.contains(item)` | A `T` that can be compared | A `Bool` |
| `list.add(item)` | A `T` | A list with one more at the end |
| `list.concat(other)` | A `List<T>` | A list with the items of both |
| `list.reverse()` | | The list from its end |
| `list.join(mark)` | A `String` | The items of a `List<String>` as one `String` |
| `list.filter(test)` | `item => Bool` | A list of those that pass |
| `list.find(test)` | `item => Bool` | An `Option<T>` with the first that passes |
| `list.any(test)` `all` | `item => Bool` | A `Bool` |
| `list.map(change)` | `item => ...` | A list of what the function gives |
| `list.fold(start, step)` | A start and `(sum, item) => ...` | What the last step gives, or the start |
| `map.length()` | | How many entries it has |
| `map.get(key)` | A `String` | An `Option<T>` |
| `map.has(key)` | A `String` | A `Bool` |
| `map.set(key, value)` | A `String` and a `T` | A map with that entry |
| `map.remove(key)` | A `String` | A map without that entry |
| `map.keys()` | | A `List<String>` |
| `map.values()` | | A `List<T>` |

```keela statements
const numbers = [3, 1, 2]
const large = numbers.filter(number => number > 1)
const sum = numbers.fold(0, (sum, number) => sum + number)
const labels = numbers.map(number => "#{number}").join(", ")

var owners: Map<String, String> = {}
owners = owners.set("docs", "ada")
```

```keela statements rejected
const mixed = [1, "two"]
const owners = { "docs" = "ada", "docs" = "bob" }
const nothing = []
const total: Map<Int, String> = {}
const names = ["ada"].map(name => print(name))
const first = [1, 2].first() + 1
```

```text
1:19: this is a String, and the first item of this list is an Int. Give all of them one type
2:34: the key "docs" is there already. Remove one
3:7: nothing shows the whole type of `nothing`. Write it, as in `nothing: List<String> = ...`
4:18: the keys of a map are strings. Write `Map<String, String>`
5:35: this returns nothing, and a value is expected. Use a `for` loop
6:15: this adds numbers, and here is an Option<Int>. Say what to use when it is missing, with `else`
```

## Records

A record gives a value to each of its fields, except to those with a default. `with` makes a copy
with some of them changed.

```keela
record Report {
  title: String
  open: Bool = true
  parts: List<Report> = []
}

const first = Report { title = "First" }
const closed = first with { open = false }
const title = closed.title
```

```keela rejected
record Report {
  title: String
  open: Bool = true
}

record Endless { next: Endless }

const empty = Report {}
const wrong = Report { titel = "First", title = 1 }
const title = wrong.name
const plain = Report
```

```text
6:8: `Endless` would hold another one without end. Let one of the fields be missing, as in `Option<Endless>`
8:15: this `Report` has no `title`. Add it, as in `title = ...`, or give it a default in the record
9:24: a Report has no field `titel`. Did you mean `title`?
9:49: expected a String, found an Int. Put it into a string, as in `"{...}"`
10:21: a Report has no field `name`. It has `title` and `open`
11:15: `Report` is a type and not a value. Make one, as in `Report { ... }`
```

## Enums

```keela
enum Risk { low, high }

const risk = Risk.high
const careful = risk == Risk.high
```

```keela rejected
enum Risk { low, high, low }

const risk = Risk.hihg
const careful = risk == "high"
```

```text
1:24: `Risk` has the value `low` already. Remove one of them
3:19: `Risk` has no value `hihg`. Did you mean `high`?
4:25: this is a String, and it is compared with a Risk. Compare two values of one type
```

## Comparing

Two values are equal when everything in them is. Agents, functions, errors, and results are not
compared.

```keela
record Point { x: Int, y: Int }

const same = Point { x = 1, y = 2 } == Point { x = 1, y = 2 }
const listed = [1, 2] == [1, 2]
const missing = [1].first() == none
```

```keela rejected
agent writer { model = "fast" }
agent editor { model = "fast" }

const same = writer == editor
```

```text
4:14: two values cannot be compared as Agent. Compare something in them
```

## Missing Values

An `Option` holds a value, or nothing. `some(...)` and `none` make one, and `else` or `match` takes the
value out.

```keela
record Issue { title: String, owner: Option<String> = none }

fn owner_of(issue: Issue) -> String {
  return issue.owner else "nobody"
}

const mine = Issue { title = "Fix it", owner = some("ada") }
```

```keela rejected
record Issue { title: String, owner: Option<String> = none }

const mine = Issue { title = "Fix it", owner = "ada" }

fn owner_of(issue: Issue) -> String {
  const length = issue.owner.length()
  const title = issue.title else ""

  return issue.owner
}
```

```text
3:48: expected an Option<String>, found a String. Write it as `some(...)`
6:30: an Option<String> has no function `length`. It can be missing. Say what to do then, with `else`
7:17: a String is always there, so its `else` never runs. Remove the `else`
9:10: expected a String, found an Option<String>. Say what to use when it is missing, as in `... else other`
```

## Failures

There are no exceptions. What can fail returns a `Result`, which is `ok(...)` with a value or
`failed(...)` with a message. `Result` alone is for functions that give no value: they are fine when
they end.

```keela
fn share(total: Int, people: Int) -> Result<Int> {
  if people == 0 { return failed("Nobody is there") }

  return ok(total / people)
}

fn announce(people: Int) -> Result {
  const each = share(100, people)?

  print("Everybody gets {each}")
}

fn main() {
  announce(4)?

  const each = share(100, 0) else error {
    print("{error.message}, at {error.place}")
    return
  }

  print("{each}")
}
```

`?` passes a failure on to whoever called the function, which has to say that it can fail. In
`main` it ends the program with the message. An error keeps its `message`, and the `place` in the
source where it began.

A result that nobody looks at is a mistake, also when it has a name, is given to a function, or is in
a list. `_ = ...` ignores one on purpose. Keela does not follow each item of a list: whoever asks for
its length has looked at it.

A record and a constant at the top of a file hold no failures, because what they hold is used far from
where it was made. `?` cannot leave a `parallel for`, whose other rounds still run.

```keela rejected
fn save(text: String) -> Result {
  if text == "" { return failed("There is nothing to save") }
}

fn store(text: String) {
  save(text)
  save(text)?
  _ = save(text)

  const saved = save(text)
  const all = ["a", "b"].map(part => read()?)
}

fn read() -> Result<String> {
  return "text"
}

const loaded = read()?
const later = read()

record Page { text: Result<String> }

fn ignore(page: Result<String>) {
  parallel for part in ["a", "b"] { save(part)? }
}
```

```text
6:3: this can fail, and nothing looks at the failure. Pass it on with `?`, handle it with `else`, or ignore it with `_ = ...`
7:13: `store` does not say that it can fail. Let it return `Result`, or handle the failure with `else`
10:9: `saved` can hold a failure, and nothing looks at it. Pass it on with `?`, handle it with `else`, or ignore it with `_ = ...`
11:44: `?` cannot pass a failure out of a small function. Use a `for` loop, or handle the failure with `else`
15:10: expected a Result<String>, found a String. Write it as `ok(...)`
18:22: there is no function here that could pass a failure on. Handle it with `else`
19:7: `later` can hold a failure, and it belongs to no function. Handle the failure here with `else`, or do this in a function
21:21: a record holds no failure, and `text` could be one. Handle it first, and keep what came out of it, such as an Option or a message
23:11: `page` can hold a failure, and nothing looks at it. Pass it on with `?`, handle it with `else`, or ignore it with `_ = ...`
24:47: `?` cannot leave a `parallel for`, whose other rounds still run. Handle the failure with `else`, or end the round with it and look at the list after
```

## Functions

A function gets as many values as it names, and those with a default may be left out from the end.
Every way through it ends with a `return` when it returns something. `main` returns nothing, or a
`Result` without a value.

```keela
fn greet(name: String, times: Int = 1) -> String {
  for round in 1 to times { print("Hello {name}, {round}") }

  return name
}

fn main() {
  const once = greet("ada")
  const twice = greet("ada", 2)
  const all = ["ada", "bob"].map(greet)

  print("{once}, {twice}, {all.length()}")
}
```

```keela rejected
fn first(name: String) -> String {
  if name != "" { return name }
}

fn second(times: Int = 1, name: String) {
  return times
}

const none_given = first()
const wrong = first(1)
const lost = missing(1)
const small = x => x + 1
```

```text
3:1: `first` can end here without returning its String. Add a `return`
5:27: `name` needs a value, and one before it does not. Put the parameters with a default last
6:10: `second` does not say that it returns something. Write its type, as in `fn second(...) -> Int`
9:20: `first` takes 1 value, and this gives 0. Write it as in `first("...")`
10:21: expected a String, found an Int. Put it into a string, as in `"{...}"`
11:14: there is no `missing` here. Write it, as in `fn missing(...) { ... }`, or bring it with `use`
12:15: nothing here says what `x` can be. Write a function with `fn`, or put this into a call such as `.map(...)`
```

## Names

A name means one thing. Inside of a function it cannot be one that the function or the top of the
file has already. Two functions, or two loops after each other, can use the same one.

A `var` can change, and nothing else can. A small function and a round of `parallel for` can read
what is around them, and not change it.

```keela statements
var total = 0

for number in [1, 2] { total = total + number }
for number in [3, 4] { total = total + number }
```

```keela rejected
const limit = 3

fn count(numbers: List<Int>) -> Int {
  const limit = 5
  const total = 0
  var seen = 0

  for number in numbers { total = total + number }
  parallel for number in numbers { seen = seen + 1 }

  numbers = []
  limit = 4
  sum = total

  return seen
}
```

```text
4:9: `limit` is taken already, on line 1. Choose another name
8:27: `total` never changes. Declare it with `var` instead of `const`
9:36: `seen` cannot change inside of a small function or a `parallel for`. Give back a value, and collect the values outside
11:3: `numbers` was given from outside and never changes. Copy it into a variable first, as in `var changed = numbers`
12:3: `limit` never changes. Declare it with `var` instead of `const`
13:3: there is no `sum` here. Declare it first, as in `var sum = ...`
```

## Choosing And Repeating

A condition is a `Bool`. Used as values, `if` and `match` give the same type in every case.

```keela
enum Risk { low, high }

fn advice(risk: Risk, rounds: Int) -> String {
  const again = if rounds > 1 { "again" } else { "once" }

  return match risk {
    Risk.low => "Merge {again}"
    Risk.high => "Look {again}"
  }
}
```

```keela statements rejected
const names = ["ada"]

if names.length() { print("Some") }
if names.length() == 1 { print("One") } else { print("More") }

const label = if names.length() > 1 { "many" }
const size = if names.length() > 1 { "many" } else { 1 }

for name in names.first() { print("{name}") }
names.length() == 1
break
```

```text
3:4: expected a Bool, found an Int. Compare it with something, as in `... == ...`
6:15: this has no value when the condition does not hold. Add an `else { ... }` that gives one
7:54: this gives an Int, and an earlier case a String. Give the same type in every case
9:13: `for` goes through a list, and this is an Option<String>. Say what to do without one: `else []`
10:1: this value is not used. One `=` gives a variable a new value
11:1: `break` stands only in a loop. Leave a function with `return`
```

## Covering Every Case

A `match` has an arm for every value there can be. An arm that nothing reaches is a mistake.

```keela
enum Risk { low, high }

fn describe(found: Option<Result<Risk>>) -> String {
  return match found {
    some(ok(Risk.low)) => "low"
    some(ok(risk)) => "{risk}"
    some(failed(error)) => error.message
    none => "nothing"
  }
}
```

```keela rejected
enum Risk { low, medium, high }

fn describe(risk: Risk, found: Option<Bool>, count: Int) {
  match risk { Risk.low or Risk.high => print("Fine") }
  match found { some(true) => print("Yes"), none => print("No") }
  match count { 0 => print("None"), 0 => print("Again") }

  match risk {
    other => print("{other}")
    Risk.low => print("Low")
  }

  match count { "one" => print("One"), _ => print("Other") }
}
```

```text
4:9: this does not cover `Risk.medium`. Add `Risk.medium => ...`, or `_ => ...` for everything else
5:9: this does not cover `some(false)`. Add `some(false) => ...`, or `_ => ...` for everything else
6:9: this does not cover every Int. Add `_ => ...` for everything else
6:37: nothing gets here, because the patterns before it fit all of this. Remove it, or move it up
10:5: nothing gets here, because the patterns before it fit all of this. Remove it, or move it up
13:17: this fits a String, and the value is an Int. Write a whole number, as in `1`
```

## Any

`Any` is a value whose type is not known, and the only way around the checks. It has to be written,
and it has no use until `as` has found out what it is, which can fail. Two of them are not compared.

```keela
record Report { title: String }

fn title_of(answer: Any) -> Result<String> {
  const report = answer as Report?

  return ok(report.title)
}
```

```keela rejected
fn title_of(answer: Any) -> String {
  const name = "ada" as String else ""

  return answer.title
}
```

```text
2:16: `as` finds out what an Any is, and this is a String. Remove the `as`
4:17: an Any has no field `title`. Check what it is first, with `as`
```

## Agents

`agent`, `setup`, `skill`, `hook`, and `mcp` make an `Agent`, a `Setup`, a `Skill`, a `Hook`, and an `Mcp`.
[Setups](setups.md) has their fields. `ask` gives a `Result<String>`, or a result of the type after `as`.

```keela
record Verdict { ready: Bool, reasons: List<String> }

agent judge {
  targets = [desk]
  instructions = "Judge the change."
}

pub const reviewers = for language in ["rust", "go"] {
  agent "{language}-reviewer" { description = "Reviews {language}" }
}

allow { ask = ["desk"] }

fn main() {
  const verdict = ask judge "Is this ready?" as Verdict?

  if verdict.ready { print(verdict.reasons.join(", ")) }
}
```

```keela rejected
agnet judge { description = "Judges changes" }
agent helper { description = "Helps" }

fn main() {
  const answer = ask "helper" "Is this ready?"?
  const other = ask helper 5 as Agent?
}
```

```text
1:1: there is no kind of block `agnet`. Did you mean `agent`?
5:22: expected an Agent, found a String. Change one of the two
6:28: expected a String, found an Int. Put it into a string, as in `"{...}"`
6:33: an Agent cannot be read from data. Ask for strings, numbers, enums, and records of them
```

## Answers Of Agents

After `ask`, `as` says what the answer has to be. Keela makes a JSON Schema from the type and gives it to the plugin of the agent. An answer
that does not fit is a failed result, and the agent is not asked again.

```keela
enum Verdict { approve, reject }

record Problem { line: Int, text: String }

record Review {
  verdict: Verdict
  problems: List<Problem> = []
  summary: Option<String>
}

agent reviewer { targets = [desk], instructions = "Look for bugs." }

allow { ask = ["desk"] }

fn main() {
  const review = ask reviewer "Review this folder" as Review else error {
    print(error.message)
    return
  }

  print("{review.verdict}: {review.summary else "nothing more to say"}")
}
```

```text
`reviewer` gave no `Review`: `problems[2].line` is a text, and an Int was expected
```

| Type | In The Answer |
| --- | --- |
| `Bool`, `String`, an enum | `true` or `false`, a text, and the name of one value |
| `Int` | A number without a part behind the dot, so `5.0` is fine and `5.5` is not |
| `Decimal` | A number with at most 28 digits. It is never rounded |
| A record | An object. A field with a default can be left out and has its default then. Every other name is refused |
| `Option<T>` | The value or `null`. As a field it can also be left out: that is its default, or `none` without one |
| `List<T>`, `Map<String, T>` | A list, or an object with any names |
| `Any` | Anything. `null` becomes `none`. A whole number is an `Int`, or a `Decimal` when it is too large for one |

- **A type that no data can have is a mistake** in `keela check`: a function, an agent, a secret, a result, or an amount, whose unit nobody could be sure of.
- **A failure says where the answer is wrong,** and never repeats what the agent wrote. An entry of a map is `labels[...]` then.
- **An answer has a size:** at most 1 MB, and at most 64 values inside of each other. With the fields that it leaves out, it has at most 2 million values. A name that is there twice is refused.
- **The defaults are worked out before the agent starts.** A mistake in one costs nothing. That goes for all of them, also for those of fields that the answer has.

A type cannot say whether an answer is true. It can still have what a stranger wrote into the prompt.

## Order And Circles

Declarations can stand in any order. Functions may call each other in a circle. A constant or a default
cannot need itself, not even through a function. All defaults of a function or a record count as one
here, so a default cannot use its own function or record while it leaves out any value with a default.

```keela
const second = first + 1
const first = 1

fn even(number: Int) -> Bool { return number == 0 or odd(number - 1) }
fn odd(number: Int) -> Bool { return number != 0 and even(number - 1) }
```

```keela rejected
const first = second + 1
const second = third()

fn third() -> Int { return first }

fn fourth(count: Int = fifth()) -> Int { return count }
fn fifth() -> Int { return fourth() }
```

```text
1:7: `first` needs itself to get a value, through `second` and `third`. Give one of them a value of its own
6:4: a default of `fourth` needs itself to get a value, through `fifth`. Give one of them a value of its own
```

## Limits

Types are at most 64 levels deep, and a function takes at most 50 values. One run reports up to 100
errors for a whole project.
