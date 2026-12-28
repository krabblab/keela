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
  is stopped at once. Three things get away from this: on Linux and macOS, what moves into a process group of its own,
  as `timeout` does; on Windows, what a command starts in its very first moment; and everything, when the system kills
  the program with force.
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
