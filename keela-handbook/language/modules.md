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

## Another Repository

`import` brings in a Git repository at one commit, and gives it a name. Its files are used like those of a folder with
that name, and their paths start at the top of the repository, or at the folder that you name.

```keela ada:team/reviewer.keela
use team.style.rules

pub agent reviewer { instructions = rules }
```

```keela ada:team/style.keela
pub const rules = "Look for bugs first."
```

```keela
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

use ada.team.reviewer.reviewer

pub const team = [reviewer]
```

- **`git` is the address,** with `https://` or `ssh://`. It has no password and no token, because everybody who gets the
  source could read them. For a private repository, [Git has the login](../commands.md#a-private-repository). All fields are strings
  without values in them.
- **`revision` is the whole ID of a commit.** A branch or a tag can mean another commit tomorrow. `keela import`
  finds the ID and writes it here.
- **`folder` is where paths start** instead of the top, for a setup in a larger repository. `folder = "setups/review"` makes
  `setups/review/main.keela` to `use ada.main`. Nothing around that folder counts, so a file in it that uses one outside of it does not work.
- **Nothing is fetched on the way.** Only [`keela import`](../commands.md#an-import) gets a repository. Every other command works
  with what it brought, after comparing it with the checksum in `keela.lock`.
- **An imported file is checked and worked out like any other,** without files, network, environment, clock, or models.
  Nothing of it goes to a target until your main file offers it with `pub`. An `allow` in it gives nothing.
- **It sees only its own repository.** It cannot use your files.
- **Only the main file can import.** A file that is used and has an `import` itself is an error, wherever it comes from. So all
  addresses of a project stand in one place, and no stranger adds another one.

```keela rejected
import ada {
  git = "https://ada:hunter2@github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

import bob {
  git = "https://github.com/bob/setup"
  revision = "main"
}

import eve {
  git = "ext::sh -c id"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

import kim {
  git = "git@github.com:kim/setup.git"
  branch = "main"
}

import lee {
  git = "https://github.com/lee/work"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
  folder = "../setups"
}
```

```text
2:9: an address with a password or a token would give it to everybody who reads this. Take out what stands before the `@`, and make it invalid if you shared it. For a private repository, Keela asks Git for the login that it has saved
8:14: a revision is the whole ID of a commit, with 40 digits from 0 to 9 and a to f. A branch, a tag, or a short ID can change its meaning. Remove this import, and let `keela import add https://github.com/bob/setup --name bob --revision NAME` find it
12:9: an address begins with `https://` or `ssh://`. Write it as in `"https://github.com/ada/setup"`
18:3: an import has no field `branch`. It has `git`, `revision`, and `folder`
24:12: this is no folder that Keela can look for in a repository. Write it from the top of the repository, as in `"setups/review"`, with letters, digits, spaces, and `-_.+`. Without this field, paths start at the top
```

```keela ada.keela
pub const team = "Here"
```

```keela rejected
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

use ada
use ada.team
```

```text
6:5: this can be the repository `ada` or the file `ada.keela`. Give the import another name
7:5: this can be the repository `ada` or the file `ada.keela`. Give the import another name
```

## No Import In An Import

```keela ada:agents.keela
import bob {
  git = "https://github.com/bob/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

use bob.main.helper

pub const team = [helper]
```

```keela rejected
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

use ada
use ada.reviewer
use ada.agents
```

```text
6:5: `ada` is a whole repository. Name a file in it, as in `use ada.main`
7:5: there is no file `ada:reviewer.keela`. Paths in `ada` start at the top of its repository
ada:agents.keela:1:1: only the main file of a project can import a repository. Use another file of this repository, or a copy of what you need
```

## Not Here Yet

```keela rejected
import ada {
  git = "https://github.com/ada/setup"
  revision = "3f2a91c04d5be86f7a10c2d3e4f5061728394a5b"
}

use ada.main
```

```text
1:8: `ada` is not fetched yet. Run `keela import fetch`
```

## Limits

A path never leaves the folder of the project or the repository, not even through a link. A file has at most 4 MiB,
and a project at most 1,000 files and 8 MiB with everything that it uses. It imports at most 50 repositories.
