# Target Plugins

A target is an agent, or a platform for them, that Keela can set up. Each one is a plugin: a program that knows how
this agent keeps its files. It can be written in any language. Keela itself knows no target.

A plugin runs with the rights of the user who installs it. Keela checks what it proposes, but does not lock it in.

Today a plugin can be installed, tried, and used to check a setup, to [build its files](commands.md#files-of-a-setup), to [export what is there](commands.md#an-export), to [plan a change](commands.md#a-plan), and to [apply it](commands.md#an-apply).

## Install A Plugin

```bash
keela target add ./keela-paper
```

Keela shows the checksum of the file and asks whether you trust it. Before you agree, nothing of it runs. Then Keela keeps
a copy, asks it to describe itself, and knows its target, so a setup can name it in `targets`.

- **It is one file** that can run by itself: an executable, or on Linux and macOS a script whose first line says what runs it.
- **Get the checksum from its author** and add `--sha256 HEX`, so that nothing else is installed by mistake.
- **It stays the same.** Keela compares the copy with its checksum each time before it runs, and refuses one that was changed. Another
  version is only there once you install it, and Keela asks before one takes the place of another that still works.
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
| `write` | Which files and entries make this setup? | `write` |

One `write` serves the whole way from looking at files to installing them, so what somebody looks at is what they
get.

## Describe

```json question
{ "protocol": 1, "ask": "describe" }
```

```json answer
{
  "protocol": 1,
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
      "reads": [{ "scope": "project", "path": ".paper/" }]
    }
  }
}
```

| Field | Holds |
| --- | --- |
| `name` | What a setup calls the target: small letters, digits, and `_`, and no word of the language or name of a field |
| `title` | What people call it |
| `version` | The version of the plugin. The same one writes the same for the same setup |
| `features` | The [fields](language/setups.md) that it has something for, and for some the only `words` it knows. A field that is not here is a mistake in a setup for this target, so list only what works |
| `options` | Fields that only this target has. Each takes a `bool`, an `int`, a `text`, a `choice`, a `text_list`, or a `text_map`, whose values can hold secrets. One with a `scope` is only for a `project` or only for the `home`, and the plugin refuses it in the other one |
| `places` | The files and folders that a setup can change, in the folder of a `project` or in the `home` of a person. A folder ends with `/`. In a folder, one `*` in the name of a file stands for any letters, as in `.paper/*.paper.toml`, for a target that keeps files beside others that are none of its setup. Keela writes nowhere else for it |
| `reads` | What an export needs to see, in the same form. Keep it narrow: the folder of an agent often holds keys and old conversations too. What Keela cannot read of a file or pattern named here is always listed, before all else that is left out |

Each list has at most 200 entries, and each title, version, word, and note is one line of at most 200 characters.

## Write

```json question
{
  "protocol": 1,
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
  "protocol": 1,
  "answer": {
    "write": [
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
    ]
  }
}
```

- A `file` belongs to the setup alone. It can have `"is_executable": true`.
- A `section` is a part of a Markdown file that other things share. It has a `path` and a `text`, and Keela marks where it
  begins and ends, as in `<!-- keela begin NAME -->`.
- An `entry` is one place in a `json` or `toml` file that other things share. Its `key` has the names that lead to it.
- An `item` has the same fields as an `entry`, but its `key` leads to a list, and the value is one item of it. Use it
  where people have items of their own, as with hooks.
- One file is changed in one way: as a whole, by one section, or by entries and items of one format. What Keela did not
  write stays as it is.
- A secret is always its name, and stands only in the value of an entry or an item. Keela puts the real value there,
  quoted for the format, on the machine that applies the setup. A `file` or a `section` cannot have one. When a setup
  needs that, answer with `failed` and say so.
- A value is a `bool`, an `int`, a `decimal` in digits, a `text`, a `secret`, a `list`, or a `map` with its keys in order. Blocks also
  hold a `duration` in seconds, `tokens`, and money as `usd`, `eur`, or `gbp`, which no file has.
- A path uses `/`, plain letters, digits, `-`, `_`, `.`, and spaces, and stays in the places of the target.
- For the same setup, the answer is always the same. For one without blocks it is empty.

Keela has checked the blocks against the description before, and left out what the target does not have, so a plugin does not
have to look for it. An agent with an empty list of `tools` gets no tools. A hook that was only for tools that the target does
not have is left out as a whole.

## Export

```json question
{
  "protocol": 1,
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
  "protocol": 1,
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
- A secret can only be a value in `environment`, `headers`, or an option of the target.

## When Something Is Wrong

`failed` gives the reason to people. `speaks` lists the versions that a plugin knows, when the question has another one.
Every version of the protocol has the field `protocol`, so look at it before everything else. The answer `speaks` stays the
same in every version, and lists all versions that the plugin knows. A later Keela can then ask again in one of them.

```json answer
{ "protocol": 1, "answer": { "failed": "settings.json is no JSON: line 3" } }
```

```json answer
{ "protocol": 1, "answer": { "speaks": [1] } }
```

Keela refuses an answer with a field or a kind of change that it does not know, because leaving it out would
change what somebody agrees to.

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
| It writes a setup that uses all it has | One setup with every feature and option becomes files in its places |
| Everything it says it has changes something | Without a feature or an option, the answer is another one, or `failed`. What a block always has, such as `hook.run`, gets another value. For `words`, only the first ones are tried |
| It writes the same for the same setup | Two answers are equal |
| What it writes can be applied and removed | Keela applies that setup in an empty folder, has nothing to change then, and leaves nothing once it is removed |
| It exports what is there, also when it is broken | No files give nothing, and broken ones give an answer |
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
| It gives the answers that are stored with a fixture | `export` and `write` answer as before. `write` gets what was exported, with names instead of secrets. Without a stored answer, this is not met |
| It writes every fixture so that an export says the same again | What was exported is applied in an empty folder, and exported from there. Only the names of secrets can differ |
| It can be applied beside every fixture, and removed without a trace | A setup with everything is added to the files that are there. Nothing replaces a whole file that is there. Once it is removed, each is as before |

A failure begins with the name of the fixture. The plugin runs in its own folder and never gets to know where these are.

[`paper.rs`](../keela-host/examples/paper.rs) is a whole plugin in Rust to begin with. The crate `keela-target` does
the reading and answering there.

## Versions

The language, this protocol, and the state that Keela keeps have a number each, so that one can change without
the others. `keela version --json` shows them. Keela refuses a number that it does not know before it changes anything.
