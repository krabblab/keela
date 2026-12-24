# Permissions

A program can calculate and print. Everything else outside of it needs a permission, which its main file asks for
and whoever runs it agrees to.

## Asking

```keela
allow {
  read = ["notes", "team.md"]
  write = ["reports"]
  run = ["git"]
  connect = ["api.example.com"]
}
```

| Permission | Lets the program |
| --- | --- |
| `read` | Read these files, and everything in these folders |
| `write` | Write and remove these files, and everything in these folders. It does not include `read` |
| `run` | Run these commands, with whatever it gives to them |
| `connect` | Ask these hosts over HTTP, and send them whatever it wants |
| `connect_unverified` | The same, without checking that a host is who it says |
| `ask` | Give work to the agents of these targets, with [your account and money](#agents) |

- **Only the main file asks.** An `allow` in a file that it uses gives nothing, so a program shows all it can do
  in one place. Its list counts for all code in it, also for that of [an import](modules.md#another-repository).
- **Paths are written out.** They are strings without values in them, so reading the source is enough to know
  them. A path begins in the folder where the program runs, unless it is a whole one. `"."` is that folder with
  everything in it. `~`, a backtick, and what begins with `//` or a backslash cannot be used.
- **A link counts as the place it leads to.** A link in `notes` to a file somewhere else needs a permission for
  that other place.
- **`..` goes back in the path itself,** before any link is followed.
- **The folder itself stays.** A program that may change `reports` can remove what is in it, and not `reports`.
- **A command is a name or a path.** A name is looked for in the folders of `PATH`, and never in the folder where
  the program runs. A path is one with a `/` in it, such as `"./tools/build"`. What the command gets does not
  belong here.
- **A host is written out,** without `https://`, which is what is used. Another port than the usual one stands behind it,
  as in `"nas.local:5001"`, and is another place. `"http://localhost:3000"` is one without encryption. There is no `*`.
- **Paths and commands are found once,** before the program does anything. What it does later cannot make them mean another
  place.

A command runs with everything that you can do. It can read files that are not in the list, and use the network.
So allow a few that you know, and be careful with one that runs others, such as `sh`, `env`, or `python`.

`keela run` shows the list and asks before the first run, as [Commands](../commands.md#permissions) describes.
A program that was built carries its list with it, and nobody can add to it from the outside.

```keela rejected
allow {
  raed = ["notes"]
  write = "reports"
}
```

```text
2:3: there is no permission `raed`. Did you mean `read`?
3:11: `write` takes a list of paths. Write it as in `write = ["notes"]`
```

## Agents

`ask` in `allow` names the targets whose agents the program can ask, as `keela target list` shows them. The three plugins that come with
Keela say that their agents cannot be asked, so a program that names one is a mistake until they can. An answer is a text, or a value of the type after `as`.

```keela rejected
allow { ask = ["phone", "desc"] }
```

```text
1:16: the plugin for Phone cannot ask its agent. Choose another target, or install a version of the plugin that can
1:25: there is no target `desc`. Did you mean `desk`?
```

An agent says in its `targets` who does its work. It is the first one that the program may ask and that is here, with its plugin and its
program. When that one fails, no other takes its place.

```keela
agent fixer {
  targets = [desk]
  instructions = "Fix what the prompt says, and nothing else."
  allow { write = ["src"], run = ["make test"] }
  budget = optional(2.usd)
}

allow { ask = ["desk"] }

fn main() -> Result {
  print(ask fixer "The date in the footer is wrong."?)
}
```

Before it runs, `keela run` shows which program is started, and what each agent may do:

```text
main.keela wants to
  ask Desk (`/usr/bin/desk`), with your account and money
    fixer: runs `make test`, changes `src`, reads everything in `/home/ada/shop`
      not held: `budget`
A command can do everything that you can, also what is not in this list.
Keela cannot check that an agent keeps to this list. What it reads goes to whoever runs its model.
A yes is kept. It also counts after the agent is updated.
Allow this? [y/N]
```

Without the target in `ask`, the program does not run, and neither does one with an agent that names no target:

```keela rejected
agent fixer { targets = [desk], deny { read = [".env"] } }
agent triager { instructions = "Name one label." }

allow { ask = ["desk"] }

fn main() {
  for agent in [fixer, triager] { print(ask agent "The footer is wrong." else "") }
}
```

```text
1:40: Desk cannot hold this agent to `deny.read`. Without it more would be possible there, so it cannot be optional. Remove it, or take `desk` out of `targets`
2:1: a program asks `triager`, and nothing says on which target. Write `targets = [...]` in it. The first one that is here does the work
```

- **An agent only reads until its own [`allow`](setups.md#what-an-agent-may-do) says more.** Nobody answers its questions, so what is in `confirm` is refused.
  What the list shows as changed, run, or reached is all that its `allow` gives. It reads the whole folder where the program runs, which can be your home.
- **A limit that the target does not hold is a mistake** before anything runs, unless it stands in `optional(...)`. The list then shows it as
  `not held`. `tools`, `confirm`, and `deny` cannot be optional.
- **What a plugin does not promise is shown.** When it does not say that its agent only reads, the list says that the agent can change and run
  anything. The same goes for reading outside of the folder.
- **The agents at the top of a file are shown,** also those in a list or a map, wherever a function that `main` can call uses them. Each one has its
  `limits`: `tools`, `budget`, `confirm`, and `deny`. The budget counts for each `ask`, so a loop can cost a multiple of it.
- **A budget is more than nothing,** and so is every other limit with a number, because some agents take zero for no limit.
- **One that is only made while the program runs,** such as by a function, may do no more than one of those that the list shows for the same target. It also needs each limit of that one, or a
  stricter one. Otherwise `ask` fails and says what nobody agreed to.
- **A program that can make an agent has one more line:** `an agent made while it runs`. Such an agent may always read, and nothing limits what it
  costs. The line is there when `main` can come to an `agent` block, to a `with` that changes an agent, or to an agent inside of a record.
- **You agree to a program in its place,** and not to what is in it, because agents update themselves often. Keela asks again when another program is found, or when the
  plugin is another one, and not after an update of the agent. Whoever can write to that place can put something else there.
- **`write` can be more than it looks.** What a program puts into the settings of an agent, the plugins of Keela, its notes about what it changed, the answers that it keeps, or a folder of
  `PATH` runs later, without `run` anywhere. Then the first line for that agent is
  ``this program can run anything as you, because it can change the settings of Desk``, or ``a program in `/home/ada/bin` ``. The same is said of an agent whose
  own `allow` names such a place, and of a program that asks no agent when it may change the files of Keela. It counts what may be written, and not what is, because
  another program can have written there before. Links are followed, a letter in another case counts as the same, and a pattern as everything in the last folder before
  it. What Keela cannot follow, such as a folder that is closed to you, counts too. Nothing is refused for it. On Windows, a share of this
  same computer that is named by its network address, as in `\\192.168.1.5\share`, is not recognized. **It is about agents, their programs, and Keela,** and
  not about every tool that reads a file of a project, such as Git or `make`.
- **A letter that is not plain is named,** as in `U+0455`, because it can look like another one.
- **Each call is checked again** where the program runs, with the plugin that is there. A built program has the same list in it. Without the plugin or the
  program of the agent, `ask` fails there with a message such as `` `desk` is not installed here ``. `keela build` cannot know which places matter where the program runs, so
  for each one that writes and asks, it says that this can be enough to run anything there.
- **A list that nobody can read is refused** and never cut: more than 20 things that one agent may do, more than 30 entries that limit it, more than
  50 agents, more than 5,000 letters about all of them, or something with more than 200 letters, with a backtick, or with something that nobody sees.
  The whole question has at most 10,000 letters. What runs commands stands first.

**Text in a prompt can come from anybody,** such as the words of an issue or a change. It can mislead an agent. Whatever the list says, a misled agent can
still read what it is allowed to read, and send it to whoever runs its model. With a command or a host in its `allow` it can send it elsewhere, too.
Keela starts and stops its program. Everything inside of it is held by the agent's own controls, or by nothing. So give an agent that reads
the text of strangers no commands, and run it where no secrets are.

### How It Works

- **Keela starts the agent, and its plugin only says how.** It runs in the folder where the program runs.
- **It has a time limit:** its `timeout`, or 10 minutes without one. A `timeout` of more than 1 day is a mistake. For one call, change the agent, as in
  `ask (fixer with { timeout = 2.minutes }) "..."`. The time begins when the agent starts, and Keela gives its plugin up to 30 seconds
  before and after that.
- **It ends with everything that it started,** at its limit, when it has answered, and when the program ends. It is asked to end first, and has 10
  seconds for that. Windows gives it none. What it did until then stays.
- **At most 4 agents work at once** for one program. The others wait for their turn, which does not count as their time.
- **It writes at most 4 MB,** and an answer has at most 1 MB. Both are text in UTF-8.
- **An answer with a type is [checked](types.md#answers-of-agents)** by Keela, whatever the agent and its plugin promise.
- **An answer cannot change your terminal.** There, `print` shows `U+FFFD` for each control character and each letter that nobody sees, except line breaks and tabs. That goes for
  every text, so colors do not work either. A file or a pipe gets the text as it is.
- **Nothing is tried again,** also not after an answer that does not fit. A failure says why. Keela puts no prompt into it, but the agent's own error is a part of it and can quote what the agent was asked.
- **What you agreed to is what runs.** Right before each call, Keela compares the plugin with its checksum. The agent is the program in the place that was shown, also
  after an update.
- **The files of a call are out of reach.** They hold what the agent has to know, and stand in the folder for temporary files. When the program may read or write there, they
  stand in the folder for the caches of Keela. When it may do that everywhere, `ask` fails.

The agent gets these variables of the environment, and no others without your yes, because the others often hold keys:

| For | Variables |
| --- | --- |
| Its files and its login | `PATH`, `HOME`, `USER`, `LOGNAME`, `SHELL`, `TMPDIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `XDG_RUNTIME_DIR` |
| The language and the time | `LANG`, `LC_ALL`, `LC_CTYPE`, `TZ` |
| Its way to its model | `ALL_PROXY`, `HTTPS_PROXY`, `HTTP_PROXY`, and `NO_PROXY`, also in small letters, `SSL_CERT_FILE`, `SSL_CERT_DIR` |
| Windows | `TEMP`, `TMP`, `USERPROFILE`, `USERNAME`, `USERDOMAIN`, `HOMEDRIVE`, `HOMEPATH`, `APPDATA`, `LOCALAPPDATA`, `PROGRAMDATA`, `PROGRAMFILES`, `PROGRAMFILES(X86)`, `PROGRAMW6432`, `COMMONPROGRAMFILES`, `SYSTEMROOT`, `SYSTEMDRIVE`, `WINDIR`, `COMSPEC`, `PATHEXT`, `OS`, `NUMBER_OF_PROCESSORS`, `PROCESSOR_ARCHITECTURE` |

`KEELA_CALLS` comes with them. By this mark, Keela finds what the agent started, also when it went into a group of its own. So an agent uses the login that
it keeps in its files. `PATH` has only its whole paths, so nothing in the folder of the work is taken for a program. On Windows, `NoDefaultCurrentDirectoryInExePath` says the same to the shell.

**A plugin can name variables that its agent needs for its login,** such as one with a key. `keela target add` and the question before a program runs show
their names, and only the plugin says what they are for. Keela gives a value to the agent alone. When the agent writes one of at least 12 letters, whose name says that it is a key, the answer fails, and
no failure shows it as it is. A plugin cannot name a variable with which a program loads or runs something else, such as `LD_PRELOAD` or `NODE_OPTIONS`. A program cannot name more.

**A denial wins.** When the `deny` of an agent closes a path that its own `allow` opens, or the folder of the work, `ask` fails before the agent starts. Keela compares where the paths
lead, so another way to write one does not get around it.

**That is order, and no wall.** The agent runs as you. An agent that runs commands, or reads outside of the folder, can read what every program of yours can, such as your files and, on Linux,
the environment of Keela and of your shell in `/proc`. So start Keela without keys that no agent may see.

Some things can get away:

- **On Linux and macOS,** what drops the mark, and whose starter ends within the first second. macOS does not show the mark of its own programs, so there this goes for
  them, too. The same goes for what runs with the rights of another user.
- **When the system ends Keela with force,** as `kill -9` does, Linux asks the agent to end, and nobody ends what does not listen. On macOS the agent goes on. Windows
  ends everything.
- **Handles that were open when Keela started** do not reach an agent on Linux and macOS. On Windows, those that whoever started Keela lets others inherit do.
- **The files of a call,** which hold what the agent has to know, are in a folder that only you can open. They stay there when Keela ends with force, and
  on Windows also when somebody stops the program.

## Files

| Function | Gives |
| --- | --- |
| `files.read(path)` | The text of a file, as a `Result<String>` |
| `files.write(path, text)` | A `Result`. It replaces the file as a whole or not at all, and makes the folders on the way |
| `files.list(folder)` | The names in a folder in the order of the alphabet, as a `Result<List<String>>`. The name of a folder ends with `/` |
| `files.remove(path)` | A `Result`. It removes a file, a link, or a folder with nothing in it |

They are always there and need no `use`. `files` is no keyword: a program that calls something of its own
`files` uses that instead.

```keela
allow {
  write = ["reports"]
}

fn main() -> Result {
  files.write("reports/today.md", "All is well")?
  files.remove("reports/today.md")?
}
```

What goes wrong is a failure with the path and the reason, so the program can handle it. That includes a
missing permission:

```keela runs
fn main() {
  const text = files.read("team.md") else error {
    print(error.message)

    return
  }

  print(text)
}
```

```text
this program may not read `team.md`. Add it to `read = [...]` in the `allow` of its main file
```

A file is text in UTF-8, and a program holds all of it at once within its memory. Devices and pipes are not
read or written. A constant cannot use files, because it is worked out before anybody agreed to anything.

```keela rejected
const team = files.read("team.md") else ""
```

```text
1:14: `files.read` reaches outside, and this is worked out before anything runs. Do this in `main`, or in a function that it calls
```

## Commands

| Function | Gives |
| --- | --- |
| `commands.run(command, arguments, limit)` | What the command printed, as a `Result<String>`. It fails when the command says that it did not work |
| `commands.attempt(command, arguments, limit)` | A `Result<Finished>` with the `status`, the `output`, and the `errors`, whatever the status is |

Only the command has to be there. The arguments are a list of strings, and the limit is a duration, which is
10 minutes when nothing else is said.

```keela
allow {
  run = ["git"]
}

fn main() -> Result {
  const branch = commands.run("git", ["branch", "--show-current"])?
  const changes = commands.attempt("git", ["diff", "--quiet"], 30.seconds)?

  print("{branch.trim()} has {if changes.status == 0 { "no changes" } else { "changes" }}")
}
```

- **There is no shell.** Each argument reaches the command as it is, so spaces, `*`, and `;` mean nothing special.
- **There is no input.** A command that asks a question gets no answer, instead of waiting for one. It has no terminal
  to ask on either.
- **It runs in the folder where the program runs,** with the same environment.
- **It ends with the program.** At its limit, or when the program ends, a command and what it started are asked to
  end. The command has 2 seconds for that, and Windows gives it none. What is left when the command itself has ended
  is stopped at once. Two things get away from this on Linux and macOS: what moves into a process group of its own, as `timeout` does,
  and everything, when the system kills the program with force.
- **Its output is text in UTF-8,** and at most 10 MB. The same goes for what it says about errors, where other bytes are
  replaced.

A failure names the command and never its arguments, because they can hold something secret. It does hold the last
line that the command wrote about its errors.

## HTTP

| Function | Gives |
| --- | --- |
| `http.get(address, headers, limit)` | The body of the answer, as a `Result<String>`. It fails when the status is no success |
| `http.post(address, body, headers, limit)` | The same, after sending a body |
| `http.send(method, address, body, headers, limit)` | A `Result<Reply>` with the `status`, the `headers`, and the `body`, whatever the status is |

The headers are a map of strings, and the limit is a duration, which is 1 minute when nothing else is said. Both can be
left out, and so can the body of `http.send`. An empty body is none.

```keela
allow {
  connect = ["api.example.com"]
}

fn main() -> Result {
  const issues = http.get("https://api.example.com/issues", { "Accept" = "application/json" })?
  const made = http.send("POST", "https://api.example.com/issues", "\{\}", {}, 10.seconds)?

  print("{issues.length()} {made.status} {made.headers.get("location") else "nowhere"}")
}
```

- **The method** is `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, or `OPTIONS`. `GET` and `HEAD` send no body.
- **A redirect is followed when its host is in the list too,** up to 10 times. Another host gets none of the headers that
  the program set, except `Accept`, `Accept-Language`, `Content-Type`, and `User-Agent`. Like in a browser, a `POST`
  becomes a `GET`, unless the status is 307 or 308. Any other method stays what it is, except after a 303.
- **A request has at most 100 headers,** with 32 KB in all. Keela writes some itself, such as `Host` and `Content-Length`. The names in a `Reply` have small letters, and
  a header that came several times has its values between commas.
- **The limit is for all of it,** from looking up the host to the last byte, with every redirect.
- **An answer is text in UTF-8,** and at most 10 MB.
- **At most 100 requests are open at once.** One that reached its limit still counts, and its body still takes memory,
  until the lookup or the connection of a slow host has ended.
- **Nothing is sent twice.** A request that fails is not tried again, because it can have arrived.
- **A proxy is used** for all requests when the environment has one in `ALL_PROXY`, `HTTPS_PROXY`, or `HTTP_PROXY`. The
  first of them counts, except for the hosts in `NO_PROXY`, which have commas between them. There, `*.example.com` means
  every host below `example.com`, and `*` means all. The proxy sees which hosts a program asks, and everything that is not
  encrypted. Keela can use `http://` and `https://` proxies. With another kind a request fails, instead of going around it.
  What is in `connect_unverified` does not go through an `https://` proxy, because nobody would check that one either.

The certificate of a host has to be signed by somebody that browsers trust. The list of them comes with Keela, so
certificates that were added to a computer do not count. `connect_unverified` is for a machine of your own that signs
its certificate itself. Whoever is between you and that machine can then read and change everything.

A failure names the host and nothing else of the address, and never a header or a body, because each of them can hold
something secret.
