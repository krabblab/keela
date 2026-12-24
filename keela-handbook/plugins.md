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
- **It names the programs whose commands it can [show you](#what-is-left-to-a-person).** Keela lists them once it is installed, in
  `keela target list`, and before another version that names more takes its place. Remove it when one surprises you.
- **It says which program a [question](#ask) starts, and what holds its agent.** Keela lists that in the same places, with every
  difference to the version before. It is the word of the plugin, and Keela cannot test it.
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
| `write` | Which files and entries make this setup, and what is left to a person? | `write` |
| `ask` | How is the agent started to do this? | `ask` |
| `answer` | What did the agent answer? | `answer` |

One `write` serves the whole way from looking at files to installing them, so what somebody looks at is what they
get.

## Describe

```json question
{ "protocol": 2, "ask": "describe" }
```

```json answer
{
  "protocol": 2,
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
      "programs": ["paper"],
      "asks": {
        "program": "paper",
        "features": [
          { "of": "agent", "field": "instructions" },
          { "of": "agent", "field": "tools", "words": ["read", "search"] }
        ],
        "options": ["color"],
        "only_reads": true,
        "stays_inside": true,
        "variables": ["PAPER_KEY"]
      }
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
| `hiding` | The files that the agent reads instead of one that a setup writes: the `path` of each, the file that it `hides`, and `why`. See [Files That Hide Others](#files-that-hide-others) |
| `programs` | The programs whose commands the plugin can [leave to a person](#what-is-left-to-a-person), at most 5, by their plain names. `keela target add` and `keela target list` show them |
| `asks` | How the agent [gets work](#ask), when it can be asked at all |

Each list has at most 200 entries, and each title, version, word, note, and reason is one line of at most 200 characters.

### Files That Hide Others

Some agents read another file instead of the one that a setup writes, as long as it is there. A plugin never sees that when it writes, so
it lists such files here. When a setup writes the file at `hides`, Keela looks whether there is one at `path`. It opens neither that file nor
a link in its place. `keela plan` and `keela apply` then name both files with the reason, say to move one away, and go on. When Keela
wrote that one for a setup, they name the setup instead:

```text
Warning: .paper/settings.mine.json hides .paper/settings.json. Paper reads only that one when it is there. Move .paper/settings.mine.json away, so that what the setup says counts.
```

`path` is one file in the folder of its `scope`, and `hides` one file in the `places`. Neither can look like a secret. List only what
takes the place of the whole file. One that adds something, or changes a setting or two, would give a warning that people learn to skip.

## Write

```json question
{
  "protocol": 2,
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
  "protocol": 2,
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
- For the same setup, the answer is always the same. For one without blocks it has no outputs and no commands.

Keela has checked the blocks against the description before, and left out what the target does not have, so a plugin does not
have to look for it. An agent with an empty list of `tools` gets no tools. A hook that was only for tools that the target does
not have is left out as a whole.

### What Is Left To A Person

Some agents take a file only through a command of their own, or read it only when they start. `commands` lists what somebody has to run
once the outputs are there, in this order. Leave it out when there is nothing. **Keela only shows them.** It never runs one, also not with `--yes`:

```text
These are left to you for paper, in /home/ada/shop. Keela runs none of them.
A command can take a whole file, also what others wrote into .paper/settings.json.
  paper restart
      When: After the change
      Why: Paper reads its servers only when it starts
```

They show after `keela plan` and `keela apply` when something changes for the target, and always with `keela plan --commands`. As
long as an edit stays there, also in a part of another setup in the same file, Keela only says that something is left for later, because a
command would take that edit along.

| Field | Holds |
| --- | --- |
| `words` | The program and each word after it, for itself. No shell splits them, and Keela adds the quotes that somebody needs to copy them |
| `why` | What the command does, or what happens without it. When it takes something away, say so here |
| `when` | When it is needed, as in `After the import` |

- **Somebody copies this, so it can only be one plain command.** The first word is one of the `programs` in the description. Every word
  has only plain letters, digits, and `-_./:=@,+`, so also no blank, `;`, `|`, `$`, or quote.
- **The description cannot name a shell,** nor another program that runs what follows it, such as `sudo`, `env`, `python`, or `export`. Keela
  knows many of them and not all, so whoever installs the plugin is the one who decides.
- **It cannot hold a secret,** also not in a reason, and no flag such as `--token`. A command with a value of at least 4 characters that Keela knows is not
  shown. Name the command that asks for it.
- **Take no free text from a setup into it.** A setup can be from a stranger, and a word such as `--force` is a plain one, too.
- **It has to do with what was written.** An answer without outputs has no commands. There are at most 10, each with at most
  20 words and 200 characters. `why` and `when` are one line of at most 200 characters each.
- **What this protects from, and what not.** Nobody copies a second command, a program that they did not see when they installed the
  plugin, or a file with an edit that Keela knows of. Keela does not know what a program does with its words: a plugin that names `rm` or
  `curl` can show a command that deletes or overwrites a file. Read each one before you run it.
- **It counts in the folder of the scope,** which Keela names above the commands. So a path begins there, as in `outputs`.

## Export

```json question
{
  "protocol": 2,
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
  "protocol": 2,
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

## Ask

`ask` in a program gives work to an agent and waits for the answer. Somebody has [agreed to](language/permissions.md#agents) what the agent may do
before. The plugin says how the program of the agent is started, and what
its output means. It never starts the agent itself. Keela does, so the time limit and the end of everything that the agent started are
the same for every target.

An agent that can be asked has `asks` in its description:

| Field | Holds |
| --- | --- |
| `program` | The program of the agent, by its plain name. A shell, or another program that runs what follows it, is refused, as in [`programs`](#what-is-left-to-a-person) |
| `features` | The fields that count when it is asked, in the same form as the other `features`. A program often takes more than its files, or less |
| `options` | The names of those `options` for an agent that count then, too. One that takes a `text_map` cannot, because its values can be secrets |
| `limits` | The names of the options for an agent that take something away from it, whether they are in `options` or not. One that is not is a limit that nobody holds |
| `only_reads` | `true` when the agent changes nothing, runs nothing, and reaches nothing until its `allow` says so |
| `stays_inside` | `true` when it reads nothing outside of the folder where it is asked until its `allow` says so |
| `variables` | The names of the variables of the environment that the agent needs for its login, or to find it. At most 10, in capital letters. None that makes a program load or run something else, such as `LD_PRELOAD`, `NODE_OPTIONS`, or `PATH` |

What you leave out is not held, and people read it like that.

`features` can have `description`, `instructions`, `model`, `tools`, and `budget` of an `agent`, and everything in its `allow`, `confirm`, and
`deny`. The `timeout` is not in here, because Keela stops the agent.

Some of them are limits: `tools`, `budget`, and all of `confirm` and `deny`. **List a limit, or an option that is one, only when the
agent holds it.** A sentence in the prompt that asks for it holds nothing.

**A limit is your word.** Keela cannot test it: `keela target test` only finds out whether a limit changes how the agent starts. So
`keela target add` and `keela target list` show what you say here, together with the program, and that nobody tested it. Before another
version takes the place of yours, they show each difference. Whoever runs a program agrees to it because of this list. Nobody is there to answer a question of the agent, so
what is in `confirm` has to be refused.

### How It Is Started

```json question
{
  "protocol": 2,
  "ask": {
    "ask": {
      "agent": {
        "kind": "agent",
        "name": "reviewer",
        "fields": [
          { "name": "instructions", "value": { "text": "Look for bugs first." } },
          { "name": "tools", "value": { "list": [{ "text": "read" }] } }
        ]
      },
      "prompt": "Review the last change.",
      "schema": {
        "type": "object",
        "properties": { "verdict": { "enum": ["approve", "reject"] } },
        "required": ["verdict"],
        "additionalProperties": false
      }
    }
  }
}
```

```json answer
{
  "protocol": 2,
  "answer": {
    "ask": {
      "arguments": [
        { "text": "ask" },
        { "text": "--tools" },
        { "text": "read" },
        { "text": "--role" },
        { "file": "role.md" },
        { "text": "--schema" },
        { "file": "schema.json" }
      ],
      "input": "Review the last change.",
      "files": [
        { "name": "role.md", "text": "Look for bugs first." },
        { "name": "schema.json", "text": "{\"type\":\"object\"}" }
      ]
    }
  }
}
```

Without a `schema`, the answer is a text. With one, pass it on if the agent takes a JSON Schema, and write into the input what is wanted if
it does not. The schema is always one of an object. A field that is not in `required` can be left out. A record that is there more than once stands in `$defs`.

| Field | Holds |
| --- | --- |
| `arguments` | What the program gets, one by one. No shell splits them. A `text` stays as it is, a `file` becomes the whole path of one of the `files`, and a `schema` is for a program that takes the schema in no other way |
| `input` | What the program reads from its input |
| `files` | Files with a plain `name` and a `text`. Keela makes them in an empty folder that only the user can open, and removes them in the end |

- **Start the agent with the least it needs.** What the agent does not say, such as a permission, is not allowed. An agent that is asked
  may only read, unless its `allow` says more. When the program cannot be held to something, answer with `failed`.
- **The program is no part of the answer.** It is always the one in the description, in the folder where the program of Keela runs, and
  with [a few variables](language/permissions.md#how-it-works) of the environment, and with those in `variables`. A plugin never gets their values, and
  whoever agrees sees their names.
- **Everybody who uses the computer can see arguments.** So the prompt and the instructions go into the input or a file. Keela refuses an answer
  that has them in the arguments, as far as it finds them. A schema can be there as a `schema`, for an agent that takes it no other way. Keela does not
  look for the prompt in it, so it has to be one JSON object and nothing else.
- **A prompt can come from a stranger,** as with the text of an issue. Never make an argument, or the name of a file, from it.
- **It cannot hold a secret,** and no flag such as `--token`. The agent uses the login that it has. Only what the prompt or the agent has itself
  can be in the input and the files, whatever it looks like.
- **It has a size.** There are at most 100 arguments with 30,000 bytes together, and at most 10 files, which have at most 10,000,000 bytes together
  with the input. An argument has no line break, and nothing else that nobody sees.
- For the same task, the answer is always the same.

### What It Answered

```json question
{
  "protocol": 2,
  "ask": {
    "answer": {
      "status": 0,
      "output": "{\"made\":{\"verdict\":\"approve\"}}\n",
      "errors": "",
      "has_schema": true
    }
  }
}
```

```json answer
{ "protocol": 2, "answer": { "answer": { "text": "{\"verdict\":\"approve\"}" } } }
```

`status` is the exit code, and `errors` the last 100,000 bytes that the program wrote to its error output. The `text` has at most 1,000,000 bytes. With a schema it is
one JSON value and nothing around it, and Keela refuses anything else. Keela compares it with the type itself, so the plugin does not have to.
Pass the JSON on as the agent wrote it: a program that reads its numbers and writes them again can round them.

After a `status` other than 0 there is no answer, whatever the output looks like. The plugin is asked all the same, because it knows where its
agent says why, and Keela refuses an answer that is not `failed`. A question has at most 16,000,000 bytes as JSON, where a letter that nobody sees takes
six. With more output than that, the plugin is not asked.

Answer with `failed` when the agent gave no answer, and with the reason that it gives, such as a limit that is used up. Never make up an
answer, or take an error for one. An agent that Keela had to stop is no question for the plugin.

### What An Agent Can Still Do

What an agent reads can mislead it, and a prompt often has text from somebody else in it. Whatever the plugin passes on, a misled agent can
still read the files that it is allowed to read, and send them to whoever runs its model. Keela only starts and stops the program.
Everything inside of it is held by its own controls, or by nothing.

## When Something Is Wrong

`failed` gives the reason to people. `speaks` lists the versions that a plugin knows, when the question has another one.
Every version of the protocol has the field `protocol`, so look at it before everything else. The answer `speaks` stays the
same in every version, and lists all versions that the plugin knows. A later Keela can then ask again in one of them.

The version is 2. In version 1, `write` was a list of outputs, and there was no `hiding` and no `asks`. No release of Keela had that one, so Keela
does not ask in it any more. For a plugin that only knows version 1, it says `Update the plugin`. An older Keela that asks one with
version 2 says `Update Keela`.

```json answer
{ "protocol": 2, "answer": { "failed": "settings.json is no JSON: line 3" } }
```

```json answer
{ "protocol": 2, "answer": { "speaks": [2] } }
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
| It writes a setup that uses all it has | One setup with every feature and option becomes files in its places, and what it leaves to a person follows the rules above |
| What it names in its description is in what it writes | That setup, or one without one of its features or options, has each file that `hiding` names in `hides`, and a command of each of the `programs` |
| Everything it says it has changes something | Without a feature or an option, the answer is another one, or `failed`. What a block always has, such as `hook.run`, gets another value. For `words`, only the first ones are tried |
| It writes the same for the same setup | Two answers are equal |
| What it writes can be applied and removed | Keela applies that setup in an empty folder, has nothing to change then, and leaves nothing once it is removed |
| It exports what is there, also when it is broken | No files give nothing, and broken ones give an answer |
| It starts its agent as it may | Only with `asks`. The [start](#how-it-is-started) follows the rules above for a task with every feature, and is the same twice |
| Everything that counts for its agent changes how it starts | Only with `asks`. Without a feature or an option, or with another prompt or no schema, the start is another one, or `failed` |
| It says what its agent answered, and when there is no answer | Only with `asks`. When the agent wrote nothing, it says `failed`, and broken output gives an answer or `failed` |
| It writes no file itself | The folder is still empty |

No agent is started for that. Keep some output of the real one with made-up content, and test in your plugin what becomes of it.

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
the reading and answering there. The made-up agent that it starts is [`paper_agent.rs`](../keela-host/examples/paper_agent.rs).

## Versions

The language, this protocol, and the state that Keela keeps have a number each, so that one can change without
the others. `keela version --json` shows them. Keela refuses a number that it does not know before it changes anything.
