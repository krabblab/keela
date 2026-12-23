# How Keela Remembers What It Owns

Keela writes into folders where people keep their own files, and into files that they share with it. It may change
and remove only what it wrote, and only while nobody else changed it. This record says how it knows.

## Decision

- **One record for each project, and one for the home folder.** It has every file, section, entry, and item that Keela wrote,
  with a checksum of each. Nothing else belongs to Keela, even when it looks the same.
- **The record is in the user's folder for data,** closed to everybody else, and never in the project. So a project from
  somebody else cannot bring a record that claims files which Keela never wrote.
- **It has checksums and no contents.** Each begins with a random salt of that record. A secret that is short could
  otherwise be found in a list of checksums.
- **A checksum is for what an entry says.** Spaces, comments, and the order of names in a file can change, and the entry still
  belongs to Keela.
- **The record has a version of its own.** Keela reads the version first, and refuses one that it does not know before it
  changes anything. `keela version --json` shows it as `state`.
- **A record that Keela would not write is refused as a whole:** paths that lead out, a part that is there twice, a checksum
  that is none, or fields that nobody knows. Keela never repairs one by guessing.
- **Only one Keela changes a folder at a time.**

## Files That Others Share

- **Only the bytes of the entry change.** Comments, spaces, the ends of lines, and the digits of numbers stay as they are. Keela
  takes comments and a comma at the end in JSON, because agents do.
- **Keela remembers how much it made around an entry,** such as the table `mcp` for its first server. It goes away with the
  entry when nothing else is in it.
- **A file that Keela cannot read is not changed.** The message has the line and the column, and nothing from the file.
- **A section of a Markdown file has marks around it,** `<!-- keela begin NAME -->` and `<!-- keela end NAME -->`, because a text has no
  names of its own.

## What Was Measured

Keela adds a server to 19 files in different styles, and removes it again. Each is then byte for byte what it was, except that an
empty object can end on another line. The tests do the same with 20,000 files that are broken at random: each is refused, or
nothing but the entry changes.

## Alternatives

- **A record in the project,** as Terraform can have it. Teams could share it, but it would also come with a project of a
  stranger. A shared one is planned for later, with a lock.
- **Reading a file and writing it anew.** This is much less code, and it loses comments and changes numbers.
- **Checksums without a salt.** Then everybody who sees a record can try passwords from a list on it.
- **Leaving secrets out of the checksum.** Keela would then remove an entry in which somebody put a newer key.

## What Would Reopen This

- An agent has a third format for its files.
- People want to move a project to another folder and keep what Keela owns there.
