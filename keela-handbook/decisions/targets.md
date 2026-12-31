# How Keela Talks To Targets

Every agent keeps its setup in files of its own, and changes them often. Keela has to follow, without knowing any of them.

## Decision

- **A plugin is a program, not a library.** It can be written in any language and gets updates of its own. A crash
  ends one question and not Keela.
- **It runs once for each question.** It has no state that could be wrong, needs no end, and can be tried with `echo`.
  Starting a program costs a few milliseconds, and a plan asks each target only a few times.
- **It says what should be there, and not what to do.** The difference to what is there, the question to the user, the writing, and the
  way back after an error are the same for every target. They are in one place, where they can be tested well.
- **One answer serves `build`, `plan`, and `apply`.** With one for each, a plugin could show one thing and do another.
- **Shared files are changed by entry.** A plugin that sends back a whole settings file would have to keep everything else
  in it. Keela can keep it for all of them, and knows which entry it owns.
- **A list that others share is changed by item.** The hooks of a person and those of a setup are often in one list. An
  entry for the whole list would take the other ones away. Keela knows its items by their value, because their place
  changes.
- **A secret never stands in a text.** Only Keela sees its value, and a text can be quoted in many ways, so a line break in a key
  could change what a file says. In an entry, Keela writes the format itself.
- **It gets the files it asked for, and no others.** What it reads and what it writes are two lists, because the home of an
  agent also holds keys. Keela writes nowhere else, so a mistake in a plugin does not reach the rest of a home.
  A place can also be the files of one folder whose names end alike, for a target that keeps its profiles beside those keys.
- **A plugin lists all versions it knows.** That answer never changes, so a later Keela can fall back to an older
  version, and a new one does not cut off every plugin at once.
  Before the first release, nobody has a plugin of an older version, so Keela only knows the last one, and says which side to update.
- **A target that imports a file gets that file, and its own command stays with a person.** Krabb changes its configuration by itself, so
  Keela never writes there. An import can replace more than a plan can show, so the page of the target says which command to run, and what
  it takes away. Such a file belongs to the setups as a whole, so that nothing which somebody else put into it is taken along
  without a word.
- **A command that is left to a person is shown and never run.** The plugin says it with what it writes, because it depends on that. It is
  a list of plain words and not a line, so that Keela can hold it to one program, and no text of a setup becomes a second one. The plugin names
  its programs when somebody installs it, because no list of dangerous ones is ever complete. It waits as long
  as the file is not what the setup says, because it would take that along.
- **A file that hides another one is only looked for.** The plugin names it in its description, and never hears whether it is there, and Keela opens
  nothing. It is a warning and no conflict: the file is of a person, who can want it exactly so.
- **A program that takes a file is run by Keela, and not by its plugin.** The commands are fixed words in the description, so whoever installs the plugin sees all that
  can ever run, and no text of a setup becomes one. What comes of them needs the plugin, because each program says it in its own way. Commands that depend on a setup stay with a person.
  One yes is for the whole plan, also for a restart, as people know it from Terraform. An edit in the program holds back the whole file, because Keela would otherwise have to write
  something into the file of a setup that the setup does not say.
- **A program is only of a setup once Keela saw that it has all of it.** An exit code is a claim, and after a failure nobody knows who changed what. So what somebody did in between is
  theirs, and what the file brings counts as new until then, whoever wrote it.
- **A plugin says where its program comes from, and Keela gets it.** The plugin only has words for it: a few hosts, addresses with the version in them, and where the checksum stands.
  So whoever installs the plugin sees every host, one place checks each download, and a script of a vendor, which no plan could show, never runs. A setup chooses the version and nothing
  else, because a stranger's file could otherwise name a source of its own. A checksum from the same host finds a broken download, and not a host that somebody took over. Signatures come after it.
- **An installed program has a folder of its own, and the user a link to it.** The older version works until the new one is complete, a program finds the helpers that came with it, and
  going back or removing takes one step. What somebody else put in the way of the link moves aside and is not deleted. Windows has a small script in the place of the link, because a link needs rights there
  that most people do not have.
- **A program is asked for its version, each time.** It can update itself, and somebody else can install another one. A note of Keela would not know.
- **A program that keeps settings changes its version itself.** Krabb makes a way back before an update, and Keela could not. The plan also asks it about its settings before anything changes, and
  another version could answer differently. So Keela brings one where none is, gives it the file only when it has no settings, and names the command for the rest.
- **What a target lacks is left out and named, and no word in the source allows it.** A switch of the agent is meant to take one word. A mark such as
  `optional(...)` on every field would only repeat what the plugin says already, and somebody who writes for one agent cannot know which marks the next
  one needs. Limits are the exception, because without one the agent can do more, and only a person can want that.
  A hook that can stop a tool is none of them: most agents have no hooks at all, so nobody with one could switch. Its line says what is lost.
- **What is unknown is refused.** An older Keela that ignored a new field would do less than the plan
  of the plugin says, and nobody would see it.
- **The environment is not passed on.** It holds keys of other programs, which end in logs when a plugin fails.
- **Keela keeps a copy with its checksum.** What runs later is what the user agreed to, also when the first file changes. What
  the plugin says about itself is kept too, so checking a setup runs nothing.
- **Keela downloads no plugin.** Where one comes from, and whether to trust it, is for the user to decide. A setup that could
  bring its own would run code of a stranger.

This keeps mistakes away and not attacks. A plugin has the rights of its user, so only the user installs one.

## Alternatives

- **Plugins as WebAssembly.** They could really be locked in. But authors would need a toolchain for it, and some
  targets are changed through their own commands, which such a plugin could not run.
- **One process that stays, with many messages.** It is faster for hundreds of questions. It also needs numbers for
  messages, a way to end, and an answer to what happens when it hangs in between.
- **Plugins that write themselves.** They would be shorter. Then nobody could promise that only what was shown
  happens, or bring back what was there before.

## Open Again When

- a program needs commands with something from a setup in them, which no list of fixed words has;
- an agent can only be installed by a script, or its source has no checksums;
- starting a plugin takes long enough to be felt.
