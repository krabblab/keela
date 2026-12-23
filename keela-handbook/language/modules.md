# Files And Projects

A project is a folder of Keela files. The one that is run, checked, or applied is its main file, and the
folder of that file is where every `use` begins.

## Using Another File

`use team.reviewer` looks for `team/reviewer.keela`. When there is no such file, it looks for `reviewer` in
`team.keela`. What it brings goes by the last name of the path. A type needs a `use` of its own.

Keela first reads every file, and looks at types and private names once all of them can be read.

```keela team/prompts.keela
pub const style = "Be brief."

pub record Rule { text: String }

pub fn joined(rules: List<Rule>) -> String {
  return rules.map(rule => rule.text).join("\n")
}

const draft = "Not ready"
```

```keela
use team.prompts
use team.prompts.style
use team.prompts.Rule

const rules = prompts.joined([Rule { text = style }])
```

```keela rejected
use team.prompts
use team.prompts.draft
use team.prompts.stile
use team.reviewer
use teams

const missing = prompts.rules
const file = prompts
```

```text
4:5: there is no file `team/reviewer.keela` or `team.keela`. Paths start at the folder of `main.keela`, the file that began
5:5: there is no file `teams.keela`. Paths start at the folder of `main.keela`, the file that began
```

```keela rejected
use team.prompts
use team.prompts.draft
use team.prompts.stile

const missing = prompts.rules
const file = prompts
```

```text
2:18: `draft` is private to `team/prompts.keela`. Write `pub` before it there
3:18: `team/prompts.keela` has no `stile`. Did you mean `style`?
5:25: `team/prompts.keela` has no `rules`. Look for its name there
6:14: `prompts` is a file and not a value. Take something from it, as in `prompts.other`
```

Only what is marked with `pub` can be used elsewhere. What a file brings in with `use` is not passed on.

## One Meaning

A path that could mean two things is an error, and so is a name that is taken.

```keela team.keela
pub const prompts = "Be brief."
```

```keela team/prompts.keela
pub const style = "Be brief."
```

```keela rejected
use team.prompts
```

```text
1:5: this can be the file `team/prompts.keela` or something in `team.keela`. Rename one of the two
```

## Circles

Files cannot use each other in a circle.

```keela first.keela
use second

pub const one = 1
```

```keela second.keela
use main

pub const two = 2
```

```keela rejected
use first
```

```text
1:1: these files use each other in a circle: `main.keela`, `first.keela` and `second.keela`. Move what they share into a file of its own
```

## Limits

A path never leaves the folder of the project, not even through a link. A file has at most 4 MiB,
and a project at most 1,000 files and 8 MiB.
