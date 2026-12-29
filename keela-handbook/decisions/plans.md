# How Keela Plans A Change

Nobody should find out after an apply what a setup did. `keela plan` shows everything first, and `keela apply` [does only that](applies.md).

## Decision

- **One planner for both commands.** It works out each file in memory, down to the last byte, and gives the changes, the files,
  and what Keela owns afterwards. What is shown and what is written cannot come from different code.
- **A plan compares three things:** what the setup needs, what is there, and what Keela wrote before. Only what is still as Keela
  wrote it may be changed or removed.
- **What Keela did not write is never replaced.** When it is in the way, the plan says so, the exit code is 3, and nothing can be
  applied. When it says by chance what the setup needs, it stays and does not become Keela's.
- **Everything in the way is named at once,** because each step would otherwise need another plan. For an entry, the plan compares it with
  the setup, and names what would be lost without it. Only names show, because a value there can be a secret.
- **An edit is a change of its own, and stays.** The plan shows it with a difference, and does the rest. Keela remembers what it wrote
  there, so the next plan says the same, also when the setup has that part no more. It ends when somebody overwrites the edit, takes it away, or
  takes it into the setup. An item of a list has no name to choose it by, so that belongs to the person at once, and so does everything after `keela remove`.
- **Only a name overwrites an edit.** `--yes` agrees to what a plan does, and there the edit stays. So no script loses one that nobody saw.
- **What an edit holds up is asked about again.** Only a plugin knows which part brings a server or a permission. So when somebody agrees
  to one while an old part stays, the record marks it, and it can come with every later change. The question then comes again, and the
  mark goes once no old part stays. So nothing new runs later without the question, and a plan without a change asks nothing.
- **A plan does not promise what an edit can break.** When something goes away or is different while an edit stays, it says that the edit
  can still do what it did.
- **An edit that stays is no failure, and is said last.** `keela apply` did what it was asked, so it ends with 0. Its last line and `differs` say
  that a file is not what the setup says. `keela plan --check` has an exit code of its own for that, so a script does not take it for a mistake
  in the source or for a plan that cannot be applied.
- **Nothing new goes into an edit that the setup no longer has.** That would change it without its name, so it is a conflict.
- **A difference compares the file with the setup,** because the record has no contents. It shows a value of an entry only in a place
  where the setup has one that is no secret. When a secret is not [where Keela wrote it](ownership.md), it can have moved anywhere, so
  no value of that entry shows. It covers lines of a text that look like
  one, and takes every value behind a name such as `password` for one. Nobody loses something when it covers too much.
- **What is old goes first.** In each file, Keela removes its old parts, then what it made around them, and only then adds what is
  new. So nothing that Keela wrote is in its own way, whatever kind of part it becomes.
- **Two targets can share a part** when both need exactly the same. The record names both, and the part stays until neither needs
  it. With `--target`, one of them cannot change it for the other.
- **What can run is a list of its own.** Hooks, MCP servers with their environment and headers, the files of skills, permissions,
  and options of one target come from the setup itself, and not from the files that a plugin makes. The record keeps this list for each setup, so a plan can say what is new, what is
  different, and what goes away. It has the names of secrets and no values.
- **A setup is known by its file,** and by its target. When the source no longer names a target, the plan removes what that one had.
- **The value of a secret is the environment variable with its name,** or else what the tool of a password manager gives for the place that
  the user noted with `keela secret add`. The setup never has that place: whoever wrote it could otherwise read anything out of the
  vault of whoever applies it, and send it to a server of their own. Keela starts the tool and links none of their libraries, so that they
  alone decide who may unlock a vault. The plan shows which entry gets it. Without a value, it
  says which one is missing, and an entry with it counts as a change.
- **Keela follows no link** in a place where it writes. The plan names the link, and stops there. A person can note for their home where
  a folder really is. That is in Keela's own record and not in the link, so whoever changes the link does not change where Keela writes.

## A Saved Plan

`keela plan --output FILE` keeps what the plan was made from: checksums of the source, of the plugins, of what they propose, and of
each file as it is and as it will be. `keela apply --plan FILE` plans again and goes on only when all of it is the same.

So the file is no list of orders. Whoever changes it can stop an apply, and cannot make it do something else. It has no value of a
secret and nothing from the files that are there. Checksums of files are salted, and the salt is not in the plan: it comes from a
random key in the user's folder. So whoever gets the plan cannot try short secrets on it, and only the same user can apply it.

## Alternatives

- **Applying the saved plan as it is,** as Terraform does. Then the file has to be trusted and kept safe, because it has everything
  that will be written, also secrets.
- **Asking the plugins what would run.** They are trusted, and could still describe it wrongly. The setup is what people read.
- **Taking over what already says the same.** Removing the setup would then delete a file that somebody else had before.
- **Asking for each secret.** That works only with somebody at the keyboard. It can come on top later.

- **Stopping at an edit.** Then one changed line keeps every other change from an agent, and people would delete the edit to go on.
- **Ending an apply with another code when an edit stays.** Scripts that work today would stop, although nothing went wrong.
- **One flag for all edits.** Whoever puts it into a script loses the next edit without seeing it.
- **Keeping what Keela wrote, to show just the edit.** Secrets would then be in a second place.
- **Asking only about what the held part brings.** That needs plugins to say it, and a wrong answer would let something run unseen.

## What Would Reopen This

- A plugin moves its files so that a new one is where a folder was, or differs only in large and small letters. Today the target
  has to be taken out of the setup first.
- Secrets have to come from a password manager or from the system's own store.
