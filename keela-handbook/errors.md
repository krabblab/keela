# Errors

Every error of Keela has a code, such as `K301`. This page says what each one means, with code that
causes it and code that is right. The text of an error can get better over time, while its code
always means the same.

An example with several files names the others in a comment, such as `// colors.keela`. Every example
runs as a test.

## Files

### K001

A file is not there. Commands start with `main.keela` in the current folder unless they are given
another file.

### K002

The path of a file is not one that Keela can use. A file ends in `.keela`, and its name has small
letters, numbers, and `_`, so that `use` can bring it.

### K003

A file is there and cannot be read, because it is too large, is not text in UTF-8, or belongs to
somebody else. The error names the cause.

### K004

A project has too many files, or too much code in all of them. Split it into programs that work on
their own.

### K005

A file cannot be written, because it or its folder is protected, or the disk is full. It is as it
was.

### K006

The formatter made sure that a file still means the same, and it did not, so the file was left
alone. That is a mistake of Keela. Please report it with the file on the [issues
page](https://github.com/krabblab/keela/issues).

## Reading a File

### K101

Something else belongs here. The error says what Keela looked for and what it found, and the cause
is often just before that place.

```keela fails
fn main() {
  const name "Pinch"
}
```

```keela
fn main() {
  const name = "Pinch"
  print(name)
}
```

### K102

This comes from another language. Keela has one way to write each thing, and the error shows it.

```keela fails
fn main() {
  let name = "Pinch"
}
```

```keela
fn main() {
  const name = "Pinch"
  print(name)
}
```

### K103

Names have the letters from `a` to `z`, numbers, and `_`, with at most 100 characters. A type starts
with a capital letter and everything else with a small one, so a reader always knows which it is.
Words of the language, such as `for`, cannot be names.

```keela fails
const Limit = 3
```

```keela
const limit = 3
```

### K104

A number has digits, with one dot for a Decimal and `_` between digits where it helps to read them.

```keela fails
const size = 12px
```

```keela
const size = 12
```

### K105

A string has no closing quote on its line. Text over several lines stands between three quotes.

```keela fails
const greeting = "Hello
```

```keela
const greeting = "Hello"
```

### K106

Something in a string has another meaning than its characters. A brace begins a value, a backslash
begins an escape, and a long string starts and ends on lines of its own.

```keela fails
const path = "C:\files"
```

```keela
const path = "C:\\files"
```

### K107

A brace has no partner. When the end of a file is named, look for the block whose lines are not
closed.

```keela fails
fn main() {
  print("Hello")
}
}
```

```keela
fn main() {
  print("Hello")
}
```

### K108

Code is nested too deeply or is too long to read safely, or a function takes too many values or keeps
too many of them across its loops and calls. Give a part of it its own name, or put the values into a
record.

It has no example, because one would fill this page.

### K109

Two operators stand next to each other, and nobody could say for sure which comes first, or a line
starts with an operator. Use parentheses, or end the line before with the operator.

```keela fails
const wrong = 1 < 2 < 3
```

```keela
const right = 1 < 2 and 2 < 3
```

### K110

Something that is right elsewhere stands in the wrong place, and the error names where it belongs.

```keela fails
var count = 0
```

```keela
fn main() {
  var count = 0
  count = count + 1
  print("{count}")
}
```

## Names

### K201

Nothing has this name here. It may be written in another way, stand in another block, or need a
`use`.

```keela fails
fn main() {
  print(nmae)
}

const name = "Pinch"
```

```keela
fn main() {
  print(name)
}

const name = "Pinch"
```

### K202

There is no type of this name. Declare it, or bring it from another file with `use`.

```keela fails
const open: Boolean = true
```

```keela
const open: Bool = true
```

### K203

This name has a meaning already, and one that means two things would be read wrongly. Choose another
one.

```keela fails
const size = 1
const size = 2
```

```keela
const size = 1
const width = 2
```

### K204

A `use` line leads to nothing, or to more than one thing. Its path starts in the folder of the file
that began, and the last part can be a file or something in one.

```keela fails
use colors.blue

const mine = blue

// colors.keela
pub const red = "#ff0000"
```

```keela
use colors.red

const mine = red

// colors.keela
pub const red = "#ff0000"
```

### K205

Files use each other in a circle, so none of them can come first. Move what they share into a file
of its own.

```keela fails
use other.b

pub const a = b

// other.keela
use main.a

pub const b = 1
```

```keela
use other.b

pub const a = b

// other.keela
pub const b = 1
```

### K206

Only what has `pub` before it can be used in other files.

```keela fails
use colors.red

const mine = red

// colors.keela
const red = "#ff0000"
```

```keela
use colors.red

const mine = red

// colors.keela
pub const red = "#ff0000"
```

### K207

Values need each other in a circle, so none of them can ever be known.

```keela fails
const first = second
const second = first
```

```keela
const first = 1
const second = first
```

### K208

A record holds another one of its kind, which holds another one, without end. Let it be missing
somewhere.

```keela fails
record Person { parent: Person }
```

```keela
record Person { parent: Option<Person> }
```

### K209

This names a type, a file, or a function of the language, where a value is needed.

```keela fails
enum Level { low, high }

const level = Level
```

```keela
enum Level { low, high }

const level = Level.low
```

### K210

A repository that an `import` names is not here, or is not what `keela.lock` says. Only `keela import fetch` gets it, because no other
command fetches anything. When what comes has another checksum than before, find out why before you use it.

```keela fails
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}
```

```keela
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

// ada:main.keela
pub const style = "Be brief."
```

## Types

### K301

A value has another type than the place where it is used. Keela never changes a value on its own, so
say how one becomes the other.

```keela fails
const size: String = 3
```

```keela
const size: String = "{3}"
```

### K302

Nothing here shows what type this is, such as for an empty list that nobody fills. Write the type.

```keela fails
const names = []
```

```keela
const names: List<String> = []
```

### K303

A type such as `List` needs to know what it holds, and one such as `Int` holds nothing. The keys of
a map are always strings.

```keela fails
const names: List = []
```

```keela
const names: List<String> = []
```

### K304

A value has no field of this name. A value that can be missing or failed has none before that is
handled.

```keela fails
record Pair { left: Int, right: Int }

fn sum(pair: Pair) -> Int {
  return pair.left + pair.rigth
}
```

```keela
record Pair { left: Int, right: Int }

fn sum(pair: Pair) -> Int {
  return pair.left + pair.right
}
```

### K305

Values of this type have no function of this name.

```keela fails
const count = ["a"].size()
```

```keela
const count = ["a"].length()
```

### K306

The fields of a record do not fit its declaration: one is missing, or has two values. An enum has
values and no fields, and a map holds each key once.

```keela fails
record Pair { left: Int, right: Int }

const pair = Pair { left = 1 }
```

```keela
record Pair { left: Int, right: Int }

const pair = Pair { left = 1, right = 2 }
```

### K307

A function gets another number of values than it takes, or a small function names another number of
them.

```keela fails
fn double(number: Int) -> Int {
  return number * 2
}

const result = double(1, 2)
```

```keela
fn double(number: Int) -> Int {
  return number * 2
}

const result = double(1)
```

### K308

Something is called that is no function, or a function is needed where another value stands.

```keela fails
const name = "Pinch"
const wrong = name()
```

```keela
const name = "Pinch"
const right = name
```

### K309

Only numbers and amounts can be calculated with. An Int and a Decimal do not mix, and neither do amounts
of two kinds, such as money and time. Strings are put together
with braces, as in `"{a}{b}"`, and lists with `.concat(...)`.

```keela fails
const total = 1 + 0.5
```

```keela
const total = 1.0 + 0.5
```

### K310

Two values of different types are never the same, and some values, such as functions and failures,
cannot be compared at all.

```keela fails
const same = 1 == "1"
```

```keela
const same = "{1}" == "1"
```

### K311

This value cannot be used in this way. `for` goes through lists, `with` changes records, `as` looks
into an Any, and only simple values stand in a text.

```keela fails
fn main() {
  for number in 3 {
    print("{number}")
  }
}
```

```keela
fn main() {
  for number in 1 to 3 {
    print("{number}")
  }
}
```

### K312

An Int has 64 bits. A larger number is a Decimal, which is written with a dot.

```keela fails
const large = 10000000000000000000
```

```keela
const large = 10000000000000000000.0
```

### K313

A value is needed, and here none comes out, or only sometimes. Every way through the code has to
give one.

```keela fails
fn sign(number: Int) -> String {
  if number < 0 {
    return "minus"
  }
}
```

```keela
fn sign(number: Int) -> String {
  if number < 0 {
    return "minus"
  }

  return "plus"
}
```

### K314

A function, a record, or an enum is declared in a way that nobody could use: a field twice, an enum
without values, a needed value after one with a default, or a result that is not named.

```keela fails
fn greet(greeting: String = "Hello", name: String) {}
```

```keela
fn greet(name: String, greeting: String = "Hello") {}
```

## Failures

### K401

Something can fail, and nothing looks at it, so the failure would get lost. Pass it on with `?`,
handle it with `else`, or write `_ = ...` to say that it does not matter.

```keela fails
fn save() -> Result {
  return failed("The disk is full")
}

fn main() {
  save()
}
```

```keela
fn save() -> Result {
  return failed("The disk is full")
}

fn main() {
  save()?
}
```

### K402

A `?` passes a failure on to whoever called the function, so the function has to say that it can
fail. On a value that cannot fail, it means nothing.

```keela fails
fn save() -> Result {
  return failed("The disk is full")
}

fn work() {
  save()?
}
```

```keela
fn save() -> Result {
  return failed("The disk is full")
}

fn work() -> Result {
  save()?
}
```

### K403

An `else` stands for a value that is missing or failed. Here that cannot happen, or it brings
nothing new.

```keela fails
const size = 1 else 2
```

```keela
const size = [1].first() else 2
```

### K404

A failure belongs to the function that meets it. A record or the top of a file would only hide it.

```keela fails
fn size() -> Result<Int> {
  return ok(1)
}

const fixed = size()
```

```keela
fn size() -> Result<Int> {
  return ok(1)
}

const fixed = size() else 0
```

## The Way Through a Program

### K501

A `const`, a parameter, and the item of a loop keep their value. Something that changes is a `var`.

```keela fails
fn main() {
  const count = 0
  count = 1
}
```

```keela
fn main() {
  var count = 0
  count = count + 1
  print("{count}")
}
```

### K502

There is nothing here to leave: `break` and `continue` need a loop, and `return` a function. The
rounds of a `parallel for` run at the same time, so none of them can end the others.

```keela fails
fn main() {
  break
}
```

```keela
fn main() {
  while true {
    break
  }
}
```

### K503

A value is worked out and then dropped, which is mostly a mistake. Give it a name, return it, or
remove it.

```keela fails
fn main() {
  1 + 2
}
```

```keela
fn main() {
  print("{1 + 2}")
}
```

### K504

An earlier pattern fits everything that could get here, so this one never runs.

```keela fails
fn name(number: Int) -> String {
  return match number { _ => "many", 1 => "one" }
}
```

```keela
fn name(number: Int) -> String {
  return match number { 1 => "one", _ => "many" }
}
```

### K505

A `match` has to say what happens for every value. That way, a value that is added later cannot be
forgotten.

```keela fails
enum Level { low, high }

fn name(level: Level) -> String {
  return match level { Level.low => "Low" }
}
```

```keela
enum Level { low, high }

fn name(level: Level) -> String {
  return match level { Level.low => "Low", Level.high => "High" }
}
```

### K506

A pattern can never fit the value it is compared with, or gives a name to something that is not
always there.

```keela fails
enum Level { low, high }

fn name(level: Level) -> String {
  return match level { Level.middle => "Middle", _ => "Other" }
}
```

```keela
enum Level { low, high }

fn name(level: Level) -> String {
  return match level { Level.high => "High", _ => "Other" }
}
```

## Blocks

### K601

An agent and most other blocks have a name in front of their brace. An `allow` has none.

```keela fails
agent { description = "Reviews code" }
```

```keela
agent reviewer { description = "Reviews code" }
```

### K602

There is no kind of block of this name.

```keela fails
agnet reviewer { description = "Reviews code" }
```

```keela
agent reviewer { description = "Reviews code" }
```

### K603

An `allow` holds something that is no permission, or one that is not written out. It lists paths word for word, so
that everybody can see what a program may do before it runs. That is also why a file has one `allow`, with each
permission in it once, and why `~` is not replaced by a folder. A command stands
there without what it gets, and a host without `https://` and without a path. [Permissions](language/permissions.md) has all of them.

```keela fails
const folder = "notes"

allow { read = [folder] }
```

```text
3:17: a permission is written out, so that everybody can read it. Write the path itself, as in `"notes"`, or `"."` for this whole folder
```

```keela
allow { read = ["notes"] }
```

### K604

An agent, or something that belongs to one, would not work: two have the same name, a server has no address, or a
target cannot hold it to a limit such as `deny`. What else a target has nothing for is
[left out and named](language/setups.md#what-a-target-lacks), and is no mistake. This shows once everything in the setup is worked out.
[Setups](language/setups.md) has the rules.

```keela fails
pub mcp tickets { environment = { "LEVEL" = "all" } }
```

```keela
pub mcp tickets {
  run = ["tickets-server"]
  environment = { "LEVEL" = "all" }
}
```

### K605

An `import` names a repository in a way that Keela does not take. It needs a name, an address with `https://` or `ssh://`, and the whole ID
of a commit. A `folder` is written from the top of the repository, as in `"setups/review"`. Only the main file can have an import.

```keela fails
import ada {
  git = "https://github.com/ada/setup"
  revision = "main"
}
```

```keela
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

// ada:main.keela
pub const style = "Be brief."
```

## Working Out Values

What stands at the top of a file is worked out before anything runs, and `keela check` does so too.
These errors also end a program that is running, except for `K701`.

### K701

A constant, a default, or the name of a block would reach outside, or calls a function that does. All of them
are worked out before anything runs, also in the setup of a stranger. Do it in `main`.

```keela fails
fn greet(name: String) -> String {
  print("Hello {name}")
  return name
}

const now = greet("ada")
```

```keela
fn greet(name: String) -> String {
  print("Hello {name}")
  return name
}

fn main() {
  const now = greet("ada")

  print(now)
}
```

### K702

A calculation has no result: it divides by zero, or the result is too large for its type. A Decimal has at most 28
digits, and Keela does not round one without a word.

```keela fails
const share = 100 / 0
```

```keela
const share = 100 / 4
```

### K703

The constants of a project take too many steps. Most of the time a loop has no end.

```keela fails
fn count() -> Int {
  while true {}
}

const total = count()
```

```keela
fn count() -> Int {
  var number = 0

  while number < 10 { number = number + 1 }

  return number
}

const total = count()
```

### K704

This needs too much memory, puts too many values inside of each other, or lets too many functions wait
for each other. `keela run --memory` gives a program more, and a loop needs less than a function that
calls itself.

A program stops a little before its limit, with less than a sixtieth of it left, because it would look
for unused values nearly all the time from there. In a `parallel for`, each round can only find its own
unused values, so a round that calculates for long can keep memory that another one needs.

```keela fails
fn last(number: Int) -> Int { return last(number + 1) }

const end = last(1)
```

```keela
fn last(number: Int) -> Int { return if number == 10 { 10 } else { last(number + 1) } }

const end = last(1)
```

### K705

The program ended with a failure of its own, which `main` passed on with `?` or returned. The error shows
where the failure began. Handle it with `else` when the program can go on without what failed.

```keela fails
fn read(name: String) -> Result<String> {
  if name == "" { return failed("There is no name") }

  return ok(name)
}

fn main() {
  print(read("")?)
}
```

```keela
fn read(name: String) -> Result<String> {
  if name == "" { return failed("There is no name") }

  return ok(name)
}

fn main() {
  print(read("") else "nobody")
}
```

### K706

`keela run` finds no `fn main()` in the file it was given, or `main` needs a value that nobody gives it.

```keela fails
fn main(name: String) { print(name) }
```

```keela
fn main(name: String = "ada") { print(name) }
```
