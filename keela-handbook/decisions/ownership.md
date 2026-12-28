# How Keela Remembers What It Owns

Keela writes into folders where people keep their own files, and into files that they share with it. It may change
and remove only what it wrote, and only while nobody else changed it or somebody says that the [edit](plans.md) can go. This record says how it knows.

## Decision

- **One record for each project, and one for the home folder.** It has every file, section, entry, and item that Keela wrote,
  with a checksum of each. Nothing else belongs to Keela, even when it looks the same.
- **The record is in the user's folder for data,** closed to everybody else, and never in the project. So a project from
  somebody else cannot bring a record that claims files which Keela never wrote.
- **It has what each setup can run,** in the words of [a plan](plans.md), and only the names of secrets. What somebody agreed to while
  an edit held up a part has a mark, so that the question can come again.
- **It has the places in an entry that got a secret,** as keys and without the value or a checksum of it. They end at a list, because an
  edit can move what is in one. Without them, a plan would show the old secret once the setup has none there. A record that does not
  name them counts as if a secret could be anywhere in the entry.
- **It keeps the names of the secrets of each setup,** also of those that only stand in a file by their names. One that its setup has
  no more stays as long as something that Keela wrote is not as it was. Somebody could have put the value there, and a plan
  looks for it before it shows the difference. When Keela wrote the value and cannot get it any more, or when
  a password manager does not answer, it shows none of the text.
- **It has checksums and no contents of files.** Each begins with a salt of that record, which comes from a random key that each user has. A secret that is short could
  otherwise be found in a list of checksums.
- **A checksum is for what an entry says.** Spaces, comments, and the order of names in a file can change, and the entry still
  belongs to Keela.
- **The record has a version of its own.** Keela reads the version first, and refuses one that it does not know before it
  changes anything. `keela version --json` shows it as `state`.
- **A record that Keela would not write is refused as a whole:** paths that lead out, a part that is there twice, an
  entry inside of another one, a checksum that is none, or fields that nobody knows. Keela never repairs one by guessing.
- **Only one Keela changes a folder at a time.**

## Files That Others Share

- **Only the bytes of the entry change.** Comments, spaces, the ends of lines, and the digits of numbers stay as they are. Keela
  takes comments and a comma at the end in JSON, because agents do.
- **Every change is compared with the file before it.** The entry has to say what it should, and everything else the same as
  before. Otherwise the file stays as it is, and the message says why.
- **Keela remembers what it made around its entries,** such as the table `mcp` for its first server, in a list of its own. It
  goes away with the last thing in it, whichever that is. A table that somebody else uses by then stays, also when there
  is only a comment in it.
- **A file that Keela cannot read is not changed.** The message has the line and the column, and nothing from the file.
- **A section of a Markdown file has marks around it,** `<!-- keela begin NAME -->` and `<!-- keela end NAME -->`, because a text has no
  names of its own.

## What Was Measured

Keela adds a server to 26 files in different styles, and removes it again. Each is then byte for byte what it was, except that an
empty object can end on another line, and a TOML file ends with a line end. The tests do the same with 20,000 files that are broken at random: each is refused, or
nothing but the entry and blanks around it change.

## Alternatives

- **A record in the project,** as Terraform can have it. Teams could share it, but it would also come with a project of a
  stranger. A shared one is planned for later, with a lock.
- **Reading a file and writing it anew.** This is much less code, and it loses comments and changes numbers.
- **Changing TOML with `toml_edit`.** It keeps most comments, but it writes the whole file again: with other ends of lines, in
  another order for `a.b` keys, and without a comment beside a value that goes away. Keela uses it to read files and to
  check the result, and changes the bytes itself.
- **Checksums without a salt.** Then everybody who sees a record can try passwords from a list on it.
- **Leaving secrets out of the checksum.** Keela would then remove an entry in which somebody put a newer key.

## What Would Reopen This

- An agent has a third format for its files.
- People want to move a project to another folder and keep what Keela owns there.
