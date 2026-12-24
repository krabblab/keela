# How Keela Gives Permissions

People run setups that others wrote. A program must not be able to do more than it says, and what it says must be
short enough to be read.

## Decision

- **One list, in the main file.** [`allow`](../language/permissions.md) holds plain strings, so neither a calculation
  nor another file can add to it.
- **The host decides, for each use.** The list travels inside of the compiled program. The checker and the command
  line show it and ask about it, but nothing depends on them: a built program is held to its list in the
  same way.
- **Files are opened from a folder that is allowed, and not by their whole path.** Links are followed first, and
  the place they lead to is checked. Then [cap-std](https://github.com/bytecodealliance/cap-std), which comes from
  the makers of the engine, opens it from the folder without leaving it. When something in the folder is exchanged for
  a link between the two steps, the program gets an error.
- **A link that leads out is refused the same way whatever is there.** The answer would otherwise tell a program what
  exists in places that nobody allowed.
- **A file is written beside its place and then put there.** When the disk is full or the program is stopped, the
  file before it is still whole. Only where the system does not allow this, the file is changed in its place.
- **A refusal is a failure like any other.** The program can go on without the file, and its message names the
  permission that is missing.
- **A command is allowed by its name, and not with its arguments.** Rules for arguments look safe and are not: too many
  commands run others when they are told to. The question says what a command can do instead.
- **A command runs in a group of its own,** or in a job on Windows, so that everything it started ends with it.
- **A host is allowed as a whole.** What stands behind it in an address is up to the other side, so a rule about paths would
  promise more than it holds. No `*` either: whoever can add a host to a domain could then receive what a program sends.
- **Every redirect is asked again,** by the same rule as the first address. Keela follows them itself for that reason.
- **Leaving out the check of a certificate is a permission.** It stands in the list that a user agrees to, and not in a
  call where nobody looks.
- **The trusted certificates come with Keela.** A program then works the same on every machine, also in an empty container.
- **An answer is kept for the program, its folder, its list, and where the paths lead.** It does not depend on the rest
  of the source, because changing the source cannot give it more than the list.

- **An agent is asked by its target, and never by a name that a program makes up.** The list shows what each agent of the source may do, because that
  differs more than the target does. An agent that is made later is compared with it, so nobody has to foresee it. What is shown and what decides is one value,
  so nothing can count that nobody saw.
- **A yes counts for the path of an agent's program,** and not for its content. Agents update themselves often, and whoever is asked each time learns to say yes.
- **A gap is a mistake unless the source accepts it,** and then the list shows it. A warning would scroll away, and a refusal without a way out
  would keep people from targets that hold less.
- **A built program asks its agents without a question to whoever runs it,** as with its files and commands. Whoever builds it saw the list,
  and whoever gets it has to trust them.
- **An agent gets a few variables of the environment, and not all.** A prompt can come from a stranger, and an agent that may run something could send every key that is
  there to somebody. The list is the same for each target, because the core knows no vendor. A plugin names what its agent needs beyond that, only by
  name, so that whoever agrees sees which key reaches which agent.
- **What an agent started is found by a mark in its environment.** Agents put their commands into groups of their own, so ending one group would leave them.
- **The list is never cut.** What is too long to read is refused, because the end of a path says where it leads, and because a long list hides what
  is dangerous in it.

## Alternatives

- **WASI, the files of WebAssembly itself.** It would bring whole folders and open files into the program, while
  Keela needs four functions that end with a message for people.
- **Asking at each use.** People agree without reading after the third question, and nobody is there at night.
- **Permissions on the command line, as Deno has them.** The one who writes a program knows what it needs, and the
  one who runs it does not.
- **`allow` in every file, added up.** A change deep inside of a package would then ask for more, in a place where
  nobody looks.

## Limits

- **It protects from the program, not from other programs of the user.** Those can change its files, exchange a folder
  that is allowed for a link while the program runs, and change the answers that Keela keeps.
- **A file with several names is one file.** When a second name of it stands in a folder that is allowed, it can be
  read there.
- **A new version of Keela asks again,** because a permission could cover more than before.

## What Would Reopen This

- Each supported system has a way to keep a command within the list, which needs no rights and no setup.
- People need hosts whose certificates only their company signs, and `connect_unverified` is no answer to that.
- Real programs need so many paths that nobody reads the list.
- A program has to choose a path that only its user knows, such as one that is given to it when it starts.
