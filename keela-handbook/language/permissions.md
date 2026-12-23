# Permissions

A program can calculate and print. Everything else outside of it needs a permission, which its main file asks for
and whoever runs it agrees to.

## Asking

```keela
allow {
  read = ["notes", "team.md"]
  write = ["reports"]
}
```

| Permission | Lets the program |
| --- | --- |
| `read` | Read these files, and everything in these folders |
| `write` | Write and remove these files, and everything in these folders. It does not include `read` |

- **Only the main file asks.** An `allow` in a file that it uses gives nothing, so a program shows all it can do
  in one place.
- **Paths are written out.** They are strings without values in them, so reading the source is enough to know
  them. A path begins in the folder where the program runs, unless it is a whole one. `"."` is that folder with
  everything in it. `~`, a backtick, and what begins with `//` or a backslash cannot be used.
- **A link counts as the place it leads to.** A link in `notes` to a file somewhere else needs a permission for
  that other place.
- **`..` goes back in the path itself,** before any link is followed.
- **The folder itself stays.** A program that may change `reports` can remove what is in it, and not `reports`.
- **They are found once,** before the program does anything. What it does later cannot make them mean another
  place.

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
