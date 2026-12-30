# Target Plugins

A target is an agent, or a platform for them, that Keela can set up. Each one is a plugin: a program that knows how
this agent keeps its files. It can be written in any language. Keela itself knows no target.

A plugin runs with the rights of the user who installs it. Keela checks what it proposes, but does not lock it in.

Today a plugin can be installed, tried, and used to check a setup, to [build its files](commands.md#files-of-a-setup), to [export what is there](commands.md#an-export), to [plan a change](commands.md#a-plan), and to [apply it](commands.md#an-apply).

## Install A Plugin

```bash
keela target add codex
```

This is one of the plugins that come with Keela, by the name that a setup uses. `keela target list` shows the others. A name never
means a file, so for any other plugin you give a path:

```bash
keela target add ./keela-paper
```

Keela shows the checksum of the file and asks whether you trust it. Before you agree, nothing of it runs. Then Keela keeps
a copy, asks it to describe itself, and knows its target, so a setup can name it in `targets`.

- **It is one file** that can run by itself: an executable, or on Linux and macOS a script whose first line says what runs it.
- **Get the checksum from its author** and add `--sha256 HEX`, so that nothing else is installed by mistake.
- **It stays the same.** Keela compares the copy with its checksum each time before it runs, and refuses one that was changed. Another
  version is only there once you install it, and Keela asks before one takes the place of another that still works.
- **An update of Keela brings new plugins, and changes none that you installed.** `keela target list` says which ones have another
  version by then, and `keela target add NAME` takes it. The folder `keela-plugins` beside Keela is replaced as a whole, so keep a plugin of
  your own somewhere else.
- **A Keela that you built comes with none.** Build the plugin, too, as in `cargo build --release --package keela-plugin-codex`, and install the
  file `target/release/keela-plugin-codex`.
- **It names the programs whose commands it can [show you](#what-is-left-to-a-person).** Keela lists them once it is installed, in
  `keela target list`, and before another version that names more takes its place. Remove it when one surprises you.
- **It names the commands that Keela can [run itself](#a-program-that-takes-a-file).** Keela lists every one in the same places, and before another version, each that is new.
- **A setup never installs one.** When it names a target without a plugin, `keela check` says so, and how to add it.
- **To remove it**, use `keela target remove NAME`. What it wrote for a setup stays.

The plugins are in `$XDG_DATA_HOME/keela/targets` or `~/.local/share/keela/targets` on Linux,
`~/Library/Application Support/keela/targets` on macOS, and `%LOCALAPPDATA%\keela\targets` on Windows. Only you can open the
folder, and Keela uses nothing in it when it is not closed to others.

## How It Is Asked

Keela starts the plugin once for each question. The plugin reads one line of JSON from its input, writes one to its
output, and ends with the exit code 0. Each line has at most 16,000,000 bytes, and an answer may take 30 seconds.
What the plugin writes to its error output shows only when it gives no answer.

It gets everything it needs with the question. It has only a few variables of the environment, such as `PATH` and
`HOME`, because the others often hold keys. It reads and writes no files for a setup: it proposes them, and Keela writes
them once somebody has agreed.

| Question | Asks | Answer |
| --- | --- | --- |
| `describe` | What does the target have? | `description` |
| `export` | What do these files say, as blocks? | `export` |
| `write` | Which files and entries make this setup, and what is left to a person? | `write`, or [`refused`](#what-cannot-be-written) |
| `took` | What did a command say that Keela ran, so that a program takes a file? | `took` |

One `write` serves the whole way from looking at files to installing them, so what somebody looks at is what they
get.

## Describe

```json question
{ "protocol": 3, "ask": "describe" }
```

```json answer
{
  "protocol": 3,
  "answer": {
    "description": {
      "name": "paper",
      "title": "Paper",
      "version": "1.0.0",
      "features": [
        { "of": "agent", "field": "instructions" },
        { "of": "agent", "field": "tools", "words": ["read", "edit"] },
        { "of": "agent", "field": "mcp" },
        { "of": "agent.deny", "field": "read" },
        { "of": "mcp", "field": "run" },
        { "of": "mcp", "field": "environment" }
      ],
      "options": [
        {
          "of": "agent",
          "name": "color",
          "takes": { "choice": ["red", "blue"] },
          "note": "The color of its paper"
        }
      ],
      "places": [{ "scope": "project", "path": ".paper/" }, { "scope": "home", "path": ".paper/" }],
      "reads": [{ "scope": "project", "path": ".paper/" }],
      "hiding": [
        {
          "scope": "project",
          "path": ".paper/settings.mine.json",
          "hides": ".paper/settings.json",
          "why": "Paper reads only that one when it is there"
        }
      ],
      "locks": [
        { "scope": "project", "path": ".paper/settings.json", "lock": ".paper/settings.lock" }
      ],
      "programs": ["paper"],
      "takes": {
        "program": "paper",
        "file": ".paper/settings.json",
        "steps": [
          { "does": "look", "commands": [[{ "text": "status" }]] },
          { "does": "check", "commands": [[{ "text": "check" }, "file"]] },
          { "does": "show", "commands": [[{ "text": "show" }, "new"]] },
          { "does": "save", "commands": [[{ "text": "copy" }, "new"]] },
          { "does": "take", "commands": [[{ "text": "take" }, "file"]] },
          { "does": "replace", "commands": [[{ "text": "take" }, { "text": "--all" }, "file"]] },
          { "does": "restart", "commands": [[{ "text": "restart" }]] }
        ],
        "variables": ["PAPER_HOME"]
      },
      "install": {
        "program": "paper",
        "version": ["--version"],
        "oldest": "1.2.0",
        "updates": ["update", "{version}"],
        "hosts": ["releases.paper.example"],
        "latest": { "at": "https://releases.paper.example/latest", "read": "text" },
        "checksums": "https://releases.paper.example/{version}/SHA256SUMS",
        "builds": [
          {
            "system": "linux",
            "processor": "x86_64",
            "at": "https://releases.paper.example/{version}/paper-linux-x64.tar.gz",
            "sha256": "listed",
            "packed": { "as": "tar_gz", "folder": "paper-{version}" }
          },
          {
            "system": "windows",
            "processor": "x86_64",
            "at": "https://releases.paper.example/{version}/paper-windows-x64.zip",
            "sha256": "listed",
            "packed": { "as": "zip" }
          }
        ],
        "commands": [{ "name": "paper", "file": "bin/paper" }]
      },
      "moved_by": [{ "variable": "PAPER_HOME", "folder": ".paper" }]
    }
  }
}
```

| Field | Holds |
| --- | --- |
| `name` | What a setup calls the target: small letters, digits, and `_`, and no word of the language or name of a field |
| `title` | What people call it |
| `version` | The version of the plugin. The same one writes the same for the same setup |
| `features` | The [fields](language/setups.md) that it has something for, and for some the only `words` it knows. A field that is not here is a mistake in a setup for this target, so list only what works. One with a `scope` is only for a `project` or only for the `home`, and Keela refuses it in the other one before it asks. `groups` of a channel needs `mention` too, which is on when a setup does not say it. `channels` and `to` of a schedule only go together |
| `options` | Fields that only this target has. Each takes a `bool`, an `int`, a `text`, a `choice`, a `text_list`, or a `text_map`, whose values can hold secrets. One with a `scope` is only for a `project` or only for the `home`, and Keela refuses it in the other one before it asks. When a target refuses some texts, an `example` that it takes lets `keela target test` try the option. One that keeps the agent from something says so in its [`limits`](#options-that-are-limits) |
| `places` | The files and folders that a setup can change, in the folder of a `project` or in the `home` of a person. A folder ends with `/`. In a folder, one `*` in the name of a file stands for any letters, as in `.paper/*.paper.toml`, for a target that keeps files beside others that are none of its setup. Keela writes nowhere else for it |
| `reads` | What an export needs to see, in the same form. Keep it narrow: the folder of an agent often holds keys and old conversations too. What Keela cannot read of a file or pattern named here is always listed, before all else that is left out |
| `moved_by` | The variables of the environment that move a folder of the agent. See [A Folder That A Variable Moves](#a-folder-that-a-variable-moves) |
| `by_hand` | How a person installs the program, when Keela cannot. See [A Program That A Person Installs](#a-program-that-a-person-installs) |
| `hiding` | Two files of which the agent reads only one, when a setup writes one of them: the `path` of the one that it reads, the one that it `hides`, and `why`. See [Files That Hide Others](#files-that-hide-others) |
| `locks` | What the agent locks while it changes a file that a setup writes, too: the `path` of that file, and its `lock`. See [Files That An Agent Changes, Too](#files-that-an-agent-changes-too) |
| `programs` | The programs whose commands the plugin can [leave to a person](#what-is-left-to-a-person), at most 5, by their plain names. `keela target add` and `keela target list` show them |
| `takes` | How a program [takes a file](#a-program-that-takes-a-file) that a setup wrote, when it keeps its settings itself |
| `install` | [Where the program comes from](#where-the-program-comes-from), so that Keela can install it |

Each list has at most 200 entries, and each title, version, word, note, and reason is one line of at most 200 characters.

### Options That Are Limits

Somebody who moves a setup to another agent has to hear which limits do not come along. So an option that keeps the agent from something says in `limits` which of its values do:

```json
{ "of": "setup", "name": "mode", "takes": { "choice": ["ask", "free"] }, "note": "What it asks about", "limits": { "words": ["ask"] } }
```

- `"any"` is for each value, also an empty list, such as one of the only tools that the agent has.
- `"not_empty"` is for each value that is not empty, such as a list of tools that the agent never gets.
- `{ "words": [...] }` is for those that are one of these words, or begin with one, as `deny edit *` does with `deny`. For a `bool`, the word is `true` or `false`.

A limit is about what the agent can reach, what it does without a question, and who can write to it. How long it works, what it costs, and how it looks are none. When a setup with one goes to a target that does not read it, Keela names it, unless the setup has a limit for that target in the same block.

### A Folder That A Variable Moves

Many agents look for their folder somewhere else when a variable of the environment says so. Keela would then write where nobody reads. Name each one in
`moved_by`:

| Field | Holds |
| --- | --- |
| `variable` | The name of the variable, in capital letters, such as `PAPER_HOME`. The rules are those for the variables in [`takes`](#a-program-that-takes-a-file) |
| `folder` | The folder that it moves, by its usual path in the home, such as `.paper`. It has one of the `places` in it |
| `below` | Where the folder is below the one that the variable has, such as `paper` for `XDG_CONFIG_HOME`. Leave it out when the variable has the folder itself |
| `files` | Files of the home beside that folder which the variable moves, too, such as `.paper.json`. Each is one of the `places`, right in the home, and there is no `below` then |

When the variable is set and leads somewhere else, `keela plan --home` says so, with the `keela folder add` that helps. It shows the value only when there is a
folder at it. Once somebody named the folder, Keela only looks at the variable for the `files`,
because it cannot write those somewhere else.

### A Program That A Person Installs

Keela [installs a program](#where-the-program-comes-from) only when its release has checksums. For one that has only a script, name its official addresses in `by_hand`,
in the place of `install`:

```json
{
  "program": "paper",
  "page": "https://docs.paper.example/install",
  "unix": "https://paper.example/install.sh",
  "windows": "https://paper.example/install.ps1"
}
```

When there is no such `program`, a plan shows the command with the script for this system, and the `page`. Keela never runs it, and writes the
command itself, so an address is all that comes from you. `keela target add` shows it, too.

### Files That Hide Others

Some agents read another file instead of the one that a setup writes, as long as it is there. A plugin never sees that when it writes, so
it lists such files here. When a setup writes the file at `hides`, Keela looks whether there is one at `path`. It opens neither that file nor
a link in its place. `keela plan` and `keela apply` then name both files with the reason, say to move one away, and go on. When Keela
wrote that one for a setup, they name the setup instead:

```text
Warning: .paper/settings.mine.json hides .paper/settings.json. Paper reads only that one when it is there. Move .paper/settings.mine.json away, so that what the setup says counts.
```

It also works the other way around. When a setup brings the file at `path` and there is one at `hides` that is not of the setup, the agent stops
reading that one. The plan says so once, before the new file is there:

```text
Warning: AGENTS.md is new, and hides CLAUDE.md. Paper reads only the first one. Move what it still needs from CLAUDE.md into the setup.
```

Both are one file in the folder of the `scope`, and at least one of them is in the `places`. Neither can look like a secret. List only what
takes the place of the whole file. One that adds something, or changes a setting or two, would give a warning that people learn to skip.

### Files That An Agent Changes, Too

Some agents write into the file of a setup while they run, such as when a job of theirs ran last. An agent that locks another file
for that can lose nothing to Keela, and Keela nothing to it: name both here, and Keela holds the `lock` while it reads and writes the
file at `path`. It waits 5 seconds for it, and otherwise changes nothing and says so. It never makes the lock itself, because an agent
that did not make it has written nothing yet. Keela remembers it, so it also holds the lock when the setup goes.

`lock` is one file in the folder of its `scope`, and `path` one file in the `places`. Keela uses the lock of the system for a whole file:
`flock` on Linux and macOS, and `LockFileEx` on Windows. When the agent uses another kind, do not name it here, because the two would not
see each other. The agent has to keep its lock file: with one that it deletes and makes again, both could hold a lock at once. Keela shows
the locks to whoever installs the plugin.

When the computer stops in the middle of an apply and the agent then writes into the file, Keela cannot put it back by itself. It says so, and
where the copy from before is.

## Write

```json question
{
  "protocol": 3,
  "ask": {
    "write": {
      "scope": "project",
      "blocks": [
        {
          "kind": "agent",
          "name": "reviewer",
          "fields": [
            { "name": "instructions", "value": { "text": "Look for bugs first." } },
            {
              "name": "mcp",
              "value": {
                "list": [
                  {
                    "block": {
                      "kind": "mcp",
                      "name": "tickets",
                      "fields": [
                        { "name": "run", "value": { "list": [{ "text": "tickets-server" }] } },
                        {
                          "name": "environment",
                          "value": { "map": [["TOKEN", { "secret": [{ "secret": "TICKETS_TOKEN" }] }]] }
                        }
                      ]
                    }
                  }
                ]
              }
            }
          ]
        }
      ]
    }
  }
}
```

```json answer
{
  "protocol": 3,
  "answer": {
    "write": {
      "outputs": [
        { "file": { "path": ".paper/reviewer.md", "text": "Look for bugs first.\n" } },
        {
          "entry": {
            "path": ".paper/settings.json",
            "format": "json",
            "key": ["servers", "tickets"],
            "value": {
              "map": [
                ["command", { "text": "tickets-server" }],
                ["environment", { "map": [["TOKEN", { "secret": [{ "secret": "TICKETS_TOKEN" }] }]] }]
              ]
            }
          }
        }
      ],
      "commands": [
        {
          "words": ["paper", "restart"],
          "why": "Paper reads its servers only when it starts",
          "when": "After the change"
        }
      ]
    }
  }
}
```

`outputs` is what Keela writes:

- A `file` belongs to the setup alone. It can have `"is_executable": true`.
- A `section` is a part of a Markdown file that other things share. It has a `path` and a `text`, and Keela marks where it
  begins and ends, as in `<!-- keela begin NAME -->`.
- An `entry` is one place in a `json`, `toml`, `yaml`, or `env` file that other things share. Its `key` has the names that lead to it.
  An `env` file has lines such as `NAME=value`, so its key is one name, and its value is no list and no map. It cannot have items.
  In both `yaml` and `env`, Keela refuses a file that programs could read in different ways, and says which line it is.
- In a `json` file, a step of a `key` can lead to one record of a list, by the `id` in it: `["jobs", "[id=keela-digest]", "prompt"]` is the
  `prompt` of the job with that `id`. Use it when the agent keeps its own fields in the same record. Keela makes the record when there is
  none, behind the others, and owns only the fields that the setup has. When the setup goes, so does a record that Keela made, with what the
  agent put into it, and the plan says so. It stays when somebody changed a field of Keela's, or took all of them out. Two records with one `id` are refused. An `id` is a name of letters, digits,
  `-`, and `_`.
- An `item` has the same fields as an `entry`, but its `key` leads to a list, and the value is one item of it. Use it
  where people have items of their own, as with hooks.
- One file is changed in one way: as a whole, by one section, or by entries and items of one format. What Keela did not
  write stays as it is.
- A secret is always its name, and stands only in the value of an entry or an item. Keela puts the real value there,
  quoted for the format, on the machine that applies the setup. A `file` or a `section` cannot have one. When a setup
  needs that, [refuse it](#what-cannot-be-written).
- A value is a `bool`, an `int`, a `decimal` in digits, a `text`, a `secret`, a `list`, or a `map` with its keys in order. Blocks also
  hold a `duration` in seconds, `tokens`, and money as `usd`, `eur`, or `gbp`, which no file has.
- A path uses `/`, plain letters, digits, `-`, `_`, `.`, and spaces, and stays in the places of the target.
- For the same setup, the answer is always the same. For one without blocks it has no outputs and no commands.

Keela has checked the blocks against the description before, and left out what the target does not have, so a plugin does not
have to look for it. An agent with an empty list of `tools` gets no tools. A hook that was only for tools that the target does
not have is left out as a whole.

### What Cannot Be Written

A setup can be right for Keela and still ask for something that the agent would not do, such as a name that it does not take. Do not leave it
out in silence. Answer with every part that you refuse, instead of `write`:

```json answer
{
  "protocol": 3,
  "answer": {
    "refused": [
      {
        "kind": "agent",
        "name": "reviewer",
        "field": "deny.read",
        "why": "Paper only takes names of files there. Write one such as `notes.md`"
      }
    ]
  }
}
```

Keela shows each one at its place in the source, as it shows its own mistakes:

| Field | Holds |
| --- | --- |
| `kind`, `name` | The block, also one inside of another. It has to be one from the question |
| `field` | The field, when it is one. In a permission or the part for one target, it has the name of that before it, as in `deny.read` or `paper.color`. Name it also when it is missing: then the block is shown |
| `why` | What is wrong, and then what helps. Name the value when there are several |

At most 20 are shown at once. When the mistake is in no single part, such as in how many there are, answer with `failed`.

### What Is Left To A Person

Some agents take a file only through a command of their own, or read it only when they start. `commands` lists what somebody has to run
once the outputs are there, in this order. Leave it out when there is nothing. **Keela only shows them.** It never runs one, also not with `--yes`.
What it can run itself stands in [`takes`](#a-program-that-takes-a-file):

```text
▌ Left To You For Paper
└─ paper restart
   ├─ When: After the change
   └─ Why: Paper reads its servers only when it starts

Run them in /home/ada/shop, because Keela runs none of them.
A command can take a whole file, also what others wrote into .paper/settings.json.
```

They show after `keela plan` and `keela apply` when something changes for the target, and always with `keela plan --commands`. As
long as an edit stays there, also in a part of another setup in the same file, Keela only says that something is left for later, because a
command would take that edit along.

| Field | Holds |
| --- | --- |
| `words` | The program and each word after it, for itself. No shell splits them, and Keela adds the quotes that somebody needs to copy them |
| `why` | What the command does, or what happens without it. When it takes something away, say so here |
| `when` | When it is needed, as in `After the import` |
| `undo` | What takes it back, when something stays without it. It is optional |

An `undo` is about one `file` of the same answer, and Keela shows it once that file goes, also when the setup or the plugin is gone by then:

```json
{
  "words": ["paper", "jobs", "add", "digest"],
  "why": "Paper keeps its times itself",
  "when": "Once",
  "undo": {
    "of": ".paper/digest.md",
    "words": ["paper", "jobs", "remove", "digest"],
    "why": "The job stays, and finds no file"
  }
}
```

`of` is the path of the file, and each has only one. The rules below count for its `words` and its `why`, too. Keela cannot know whether somebody
ran the first command, so the second one has to be fine without it.

- **Somebody copies this, so it can only be one plain command.** The first word is one of the `programs` in the description. Every word
  has only plain letters, digits, and `-_./:=@,+`, so also no `;`, `|`, `$`, or quote. One that is no flag can have single blanks, also with a `*` between
  them, as in `0 8 * * 1-5`. It shows in quotes, which every shell reads the same way.
- **The description cannot name a shell,** nor another program that runs what follows it, such as `sudo`, `env`, `python`, or `export`. Keela
  knows many of them and not all, so whoever installs the plugin is the one who decides.
- **It cannot hold a secret,** also not in a reason, and no flag such as `--token`. A command with a value of at least 4 characters that Keela knows is not
  shown. Name the command that asks for it.
- **Take no free text from a setup into it.** A setup can be from a stranger, and a word such as `--force` is a plain one, too. Write a longer text into
  a file, and name the file.
- **It has to do with what was written.** An answer without outputs has no commands. There are at most 10, each with at most
  20 words and 300 characters. `why` and `when` are one line of at most 200 characters each.
- **What this protects from, and what not.** Nobody copies a second command, a program that they did not see when they installed the
  plugin, or a file with an edit that Keela knows of. Keela does not know what a program does with its words: a plugin that names `rm` or
  `curl` can show a command that deletes or overwrites a file. Read each one before you run it.
- **It counts in the folder of the scope,** which Keela names above the commands. So a path begins there, as in `outputs`.

### A Program That Takes A File

Some programs keep their settings themselves, and take a file only through a command. With `takes` in the description, Keela can run that
command, so that a setup really counts after `keela apply`. The plugin only names the commands and says what came of them. The commands in `write` are left to a person only when
Keela cannot do it. [Programs That Take A File](commands.md#programs-that-take-a-file) says what people see.

| Field | Holds |
| --- | --- |
| `program` | The program, which is also one of the `programs` |
| `file` | The one file of the `places` that it takes |
| `steps` | What Keela can do. Each `does` is there at most once, and has 1 to 3 `commands`, which run one after the other. A command that fails ends the step |
| `variables` | The names of the variables of the environment that say where its settings are, at most 10, in capital letters. None that makes a program load or run something else, such as `LD_PRELOAD`, `NODE_OPTIONS`, or `PATH`, and none of Keela itself |
| `folder` | How a setup names another place than the usual one, for people who have the program more than once: the `option` of a `setup`, which takes a text, and the one of the `variables` in which the program gets it. It gets none of the others then. Keela does not start it again then, or when one of the variables has a value, because a service can be the one of the usual program. Leave it out when there is no such thing |

| Step | Does | Is Needed |
| --- | --- | --- |
| `look` | Finds out what is there, and changes nothing | Always |
| `check` | Finds out whether the program would take the file, and changes nothing | Always |
| `show` | Writes all settings of the program into a new file | Always |
| `take` | Has a program without settings take the file. It has to fail when there are some, because somebody could have made them meanwhile | Always |
| `save` | Keeps a copy of what is there. The program can choose the place | With `replace` |
| `replace` | Puts the file in the place of all settings that are there | When it can do that without a loss that nobody sees |
| `restart` | Lets a program that runs begin again with its new settings | When it needs that |

A command has no name of the program, and each word is a `text`, the word `"file"` for the whole path of the file of the setup, or `"new"` for the path of a
file that is not there yet. `check`, `take`, and `replace` have `file` once, `show` has `new` once, `save` can have `new` once, and no other step has either.
A `text` follows the rules for [commands of a person](#what-is-left-to-a-person), and none comes from a setup. `keela target add` and `keela target list` show every command, and before
another version takes the place of yours, each one that is new.

After each step, Keela asks what it means:

```json question
{
  "protocol": 3,
  "ask": {
    "took": {
      "does": "look",
      "ended": [
        {
          "status": 0,
          "output": "{\"version\":\"1.2.0\",\"home\":\"/home/ada/.paper\",\"settings\":3,\"running\":true}\n",
          "errors": ""
        }
      ]
    }
  }
}
```

```json answer
{
  "protocol": 3,
  "answer": {
    "took": {
      "stands": { "version": "1.2.0", "home": "/home/ada/.paper", "is_set_up": true, "is_running": true }
    }
  }
}
```

- **After `look`, the answer is `stands`:** the `version`, the `home` where the settings are, and whether it `is_set_up` and `is_running`. When you are not sure whether it is
  set up, say that it is. `cannot` is the reason why Keela must run nothing more, such as a version that would lose something. The commands in `write` are left to a person then.
- **After `show`, it is `settings`:** a list with a `name`, such as `channels.telegram.owner`, and the `value` of each. The text of the new file is in `file` of the question. Keela also asks this with the file of a setup and
  without any `ended`, and compares both. After `take` and `replace`, a setting of the file that the program does not have, or has with another value, counts as one that did not arrive. So give the same
  setting the same name and value each time, however the program writes it. More fields inside of a value are fine. Keela shows only names, and keeps a checksum in the place of a value.
- **After every other step, it is `done`** with `at`, the place of a copy that the program chose itself after `save`, or `null`.
- **A step that failed has no such answer.** Say `failed` with the reason of the program. A command that ends with 0 can have failed, too, when its output says so. Only after `look`
  can another `status` than 0 mean something, such as a program that was never started.

```json question
{
  "protocol": 3,
  "ask": { "took": { "does": "show", "ended": [], "file": "{\"servers\":{\"tickets\":{}}}" } }
}
```

```json answer
{
  "protocol": 3,
  "answer": { "took": { "settings": [{ "name": "servers", "value": { "tickets": {} } }] } }
}
```

### Where The Program Comes From

With `install` in the description, Keela can put the program of a target on a machine. The plugin only describes where it is. Keela alone downloads it, checks it, and unpacks
it. Name the official source of the program, and nothing that repeats it.

| Field | Holds |
| --- | --- |
| `program` | The one of the `commands` that says its version |
| `version` | The words after it that make it do so, such as `["--version"]`. Keela takes the first version in what it says |
| `oldest` | The oldest version that understands what the plugin writes. Leave it out when each one does |
| `updates` | The words after it with which it goes to another version by itself, such as `["update", "{version}"]`. Keela then installs the program only where there is none, and shows people this command for everything else. A target with `takes` needs it, and installs the program that takes its file, because Keela asks the program about its settings before anything changes |
| `needs` | What has to be on the computer already: `{ "node": "20.0.0" }` for scripts that need this version of Node.js or a newer one. Keela asks `node --version` before it downloads anything, and never installs Node.js. A target with `takes` cannot have it |
| `hosts` | The names of 1 to 5 hosts. Keela asks no other one, also when an address leads to another place, so name those as well |
| `latest` | Where the number of the newest version stands: the address `at`, how to `read` it, and the text that it comes `after`, such as `v` |
| `checksums` | The address of the file with the checksums of a version |
| `builds` | What each kind of computer gets, at most 8 |
| `commands` | What people can call [afterwards](commands.md#programs-that-a-setup-installs), 1 to 5: the `name`, and the `file` in what is unpacked. Neither has an ending such as `.exe`, which Keela adds on Windows. With `needs`, the `file` is a script with its whole name, such as `paper.js`. No command is a shell, or named like Keela |

An address begins with `https://` and one of the `hosts`. `{version}` stands for the version there, in `updates`, and in the names of files and folders. `checksums` and each build need it, so that a
version is never another one. `latest` cannot have it. An address has at most 300 characters, and each part of its path only letters, digits, and
`-_.+`, with no dot at the beginning. A version is three numbers, as in `1.4.0`, and can have more after a hyphen, as in `1.4.0-rc.1`.

| `read` | The Newest Version Is |
| --- | --- |
| `"text"` | The whole answer |
| `{ "json": ["tag_name"] }` | At the end of these names, from the outside in |
| `"redirect"` | The last part of the address that the answer leads to, as `releases/latest` on GitHub does |

| A Build Has | It Holds |
| --- | --- |
| `system` | `linux`, `linux_musl`, `macos`, or `windows`. A program for `linux_musl` needs no library of the system, so it is also for the other Linux when there is none for `linux` |
| `processor` | `x86_64` or `aarch64` |
| `at` | The address of the file |
| `sha256` | Where its checksum is in `checksums`: `"listed"` before the name of the file, as `sha256sum` writes it, which no other build has then, or `{ "json": ["linux-x64", "checksum"] }`, or `"release"`: `checksums` is [what GitHub says about a release](https://docs.github.com/en/rest/releases/releases#get-a-release-by-tag-name), and one of its `assets` has the `name` of the file with a `digest` |
| `packed` | What the file is `as`, `tar_gz` or `zip`, and the `folder` in it where everything is, or `*` for the only one at the top, whatever its name is. Without `packed`, the file is the program, and there is one command, whose `file` is its `name` |

- **People see where it comes from.** `keela target add` and `keela target list` show the addresses as far as the version, because many people can have files on one host. When another version of the plugin
  names another place, they hear of it before they agree.
- **There is always a checksum.** A source without one is none that Keela can use.
- **No script runs.** A program that only its own script can install is left to a person.
- **A script that is the program** needs `needs`, and its `file` has its whole name, such as `paper.js`. Its first line has to be `#!/usr/bin/env node`, which starts it everywhere but
  on Windows, where Keela does that.
- **A setup only chooses the version,** so nobody else's setup can name another source. The word `version` belongs to Keela then, and no option of a `setup` can have that name.
  The plugin still gets it with the other fields of its target, as in `1.4.0` or `latest`, for instance to switch off updates that the program would do by itself.

## Export

```json question
{
  "protocol": 3,
  "ask": {
    "export": {
      "scope": "project",
      "files": [
        { "path": ".paper/reviewer.md", "text": "Look for bugs first.\n" },
        { "path": ".paper/stamp.txt", "text": "?" }
      ]
    }
  }
}
```

```json answer
{
  "protocol": 3,
  "answer": {
    "export": {
      "blocks": [
        {
          "kind": "agent",
          "name": "reviewer",
          "fields": [{ "name": "instructions", "value": { "text": "Look for bugs first.\n" } }]
        }
      ],
      "left": [{ "what": ".paper/stamp.txt", "why": "Keela has nothing for a stamp" }]
    }
  }
}
```

`left` lists what no block can say, so that nobody takes a part of a setup for the whole. Each entry has one line for
what, and one of at most 200 characters for why. One block that breaks a rule makes the whole answer fail, so put what does not fit there:

- A name has only plain letters, digits, `-`, and `_`. Two blocks of one kind have different names, also when only
  large and small letters differ.
- A block has only fields that the description lists. Leave out `targets`, which Keela adds, and `is_optional`, which only a
  person can decide.
- A secret can only be a value in `environment` or `headers`, the `token` of a channel, or an option of the target.

## When Something Is Wrong

`failed` gives the reason to people. `speaks` lists the versions that a plugin knows, when the question has another one.
Every version of the protocol has the field `protocol`, so look at it before everything else. The answer `speaks` stays the
same in every version, and lists all versions that the plugin knows. A later Keela can then ask again in one of them.

The version is 3. No release of Keela had an earlier one, so Keela does not ask in one any more. For a plugin that only knows such a version, it says
`Update the plugin`. An older Keela that asks one with version 3 says `Update Keela`.

```json answer
{ "protocol": 3, "answer": { "failed": "settings.json is no JSON: line 3" } }
```

```json answer
{ "protocol": 3, "answer": { "speaks": [3] } }
```

Keela refuses an answer with a field or a kind of change that it does not know, because leaving it out would
change what somebody agrees to.

### From Version 2 To Version 3

Change the number in every answer to 3, also in `speaks`. Then look at these, because they can change what your plugin does:

- **A refusal has a place.** Answer with [`refused`](#what-cannot-be-written) where a part of a setup cannot be written. `failed` still works, and shows no place.
- **Keela refuses what is in the wrong `scope`,** so take your own check for that out.
- **A command can have an `undo`** for the time when its file goes. See [What Is Left To A Person](#what-is-left-to-a-person).
- **`hiding` works in both directions.** Add the files of a person that a new one of yours hides. See [Files That Hide Others](#files-that-hide-others).
- **`moved_by` and `by_hand` are new,** for a [variable that moves a folder](#a-folder-that-a-variable-moves) and for a [program without checksums](#a-program-that-a-person-installs).

Version 2 got these while no release had it, so a plugin from its first days may not know them. None is needed:

- `scope`, `words`, `limits`, and `example` in the description
- `locks`, for a file that the agent changes, too
- `takes` and `install`, for the program of the agent
- `yaml` and `env` as formats, and a way to one record of a list in `json`

## Try A Plugin

```bash
keela target test ./my-plugin
```

This asks the plugin everything above, in an empty folder that it takes for its home, and says which requirements it
meets. The exit code is 0 when it meets them all, and 1 when it does not. With `--json`, `requirements` has a `name`, `met`,
and `failure` for each.

| Requirement | Means |
| --- | --- |
| It describes its target | The description follows the rules above |
| It refuses a version of the protocol that it does not know | It answers with `speaks` |
| It answers what is no question with an error | It answers with `failed`, and does not crash |
| It writes a setup that uses all it has | One setup with every feature and option becomes files in its places, and what it leaves to a person follows the rules above |
| What it names in its description is in what it writes | That setup, or one without one of its features or options, has one of the two files of each `hiding`, each file that `locks` names in `path`, and a command of each of the `programs` |
| Everything it says it has changes something | Without a feature or an option, the answer is another one, or `failed`. What a block always has, such as `hook.run`, gets another value. For `words`, only the first ones are tried. The option in the `folder` of [`takes`](#a-program-that-takes-a-file) is for Keela, so it does not count |
| It writes the same for the same setup | Two answers are equal |
| What it writes can be applied and removed | Keela applies that setup in an empty folder, has nothing to change then, and leaves nothing once it is removed |
| It exports what is there, also when it is broken | No files give nothing, and broken ones give an answer |
| It reads what its program says, and when a step failed | Only with `takes`. After a command that failed, it says `failed`, and broken output gives an answer or `failed` |
| It writes no file itself | The folder is still empty |

### Try It With Whole Setups

Real setups have more in them than a made-up one. Keep some as files, and let Keela try each of them:

```text
setups/
  team/
    project/          the files of a project, such as project/.paper/reviewer.md
  person/
    home/             the files of a home folder
```

```bash
keela target test --fixtures setups --record ./my-plugin
```

`--record` stores the answers beside each setup, as `export.json` and `write.json`, where there are none yet. Read them once: later
runs compare with them. To accept another answer, delete the file and record it again. Use only made-up names and keys in there.

| Requirement | Means |
| --- | --- |
| It exports every fixture | Its files can be read, the answer follows the rules above, and it has blocks or something in `left` |
| It gives the answers that are stored with a fixture | `export` and `write` answer as before, also with the same `commands`. `write` gets what was exported, with names instead of secrets. Without a stored answer, this is not met |
| It writes every fixture so that an export says the same again | What was exported is applied in an empty folder, and exported from there. Only the names of secrets can differ |
| It can be applied beside every fixture, and removed without a trace | A setup with everything is added to the files that are there. Nothing replaces a whole file that is there. Once it is removed, each is as before |

A failure begins with the name of the fixture. The plugin runs in its own folder and never gets to know where these are.

[`paper.rs`](../keela-host/examples/paper.rs) is a whole plugin in Rust to begin with. The crate `keela-target` does
the reading and answering there.

## Versions

The language, this protocol, and the state that Keela keeps have a number each, so that one can change without
the others. `keela version --json` shows them. Keela refuses a number that it does not know before it changes anything.
