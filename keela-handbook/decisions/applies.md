# How Keela Changes Files

A setup is spread over several files, and a machine can stop between two of them. Nobody should have to find out which half is there.

## Decision

- **All or nothing.** `keela apply` and `keela remove` do a whole [plan](plans.md). When one file cannot be written, the ones before
  it get their old content and rights back.
- **A copy of every file comes first,** before and after the change, in one file beside the record. Only the user can read it. It is
  deleted once all is well, because it can have secrets.
- **The record is written last.** With it, the change is complete. A copy that is still there tells the next Keela whether that
  happened: the copy names the checksum of the record that belongs to it.
- **An interrupted change is put back by the next `keela apply` or `keela remove`,** which says so. `keela plan` only tells about it,
  because it changes nothing.
- **What somebody changed since is not touched,** not even to put it back. Then the error names the file and where the copy is.
- **Each file is compared with the plan once more** right before the first change.
- **A file is written beside the old one and then takes its place,** so nobody ever reads half of it. It keeps its rights, and a new
  one with a secret can be read by its owner alone.
- **Folders that Keela made go away** with the last thing in them. The record names them. Nothing removes a folder with something in it.

## Questions

- **One about the changes, and another about what can run.** Hooks, MCP servers, files of skills, permissions, and options of a target
  are easy to overlook in a long list of files. `--yes` answers the first question and `--allow` the second. Neither stands for both,
  so a script says what it accepts.
- **A saved plan answers the first question,** because somebody read it already, and it is done only while everything is the same.
- **Removing needs one answer.** Nothing new can run because of it.

## Alternatives

- **Writing both checksums into the record before a change.** Then no copy is needed, but nothing can bring back what was there.
- **Keeping old versions for an undo.** Secrets would stay on the disk for good. The setup is in version control, and applying the old
  one is the undo.
- **Asking before an interrupted change is put back.** Until then nobody can say what is there, and the only other answer is to
  leave it broken.

## What Would Reopen This

- Setups go to machines elsewhere, where a connection can end in the middle.
