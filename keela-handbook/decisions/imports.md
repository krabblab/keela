# How Keela Imports A Repository

Somebody who shares a setup is a stranger to most people who use it. So what they get has to stay the same, and looking at it has
to be safe.

## Decision

- **A block names the address and the commit,** as in `import ada { git = "...", revision = "..." }`, and `use ada.team.reviewer` takes
  something from it. Both forms are there already: a block about the file itself, like `allow`, and a path that begins with a name. So the
  language gets no new word, and the commit stands in one place, however many lines use it.
- **Only a whole commit ID is a pin.** Branches and tags move. `keela import add` and `update` look one up, show both, and write the ID.
- **Fetching is a command of its own.** `check`, `plan`, `apply`, `build`, and `run` never fetch anything. They name
  `keela import fetch` when something is missing. So looking at a project cannot tell anybody that somebody looks.
- **The checksum is about what Keela uses:** the names and bytes of the files that a `use` can name. It stands in `keela.lock`, in the
  project. Git's own ID is a SHA-1, for which people can make two contents.
- **A different checksum for the same commit is an error.** Nothing in Keela replaces an entry. Only a person can, by removing it.
- **What is on this computer is compared each time.** The files that were compared are the ones that are used, from memory.
- **Keela runs the installed `git`,** with settings that a repository cannot change: only `https` and `ssh`, no redirects, no
  questions, no hooks, no submodules, and no Git configuration of the user. On Windows, that of the
  system still counts, because only it says where the certificates are. Keela stops Git when it takes too long or too much.
- **A server that asks for a login gets the one that Git has saved.** First, Git asks without one. Only when the server wants one, Keela
  runs `git credential fill` with the settings and the environment of the user, because their helper needs both, and gives it nothing but
  the address. It tries again with the answer, which Git gets in its environment. So the settings of the user still change nothing about
  how a repository is fetched. Keela saves no login and tells no helper to forget one.
- **An import can begin at a folder.** Its address, its commit, and its folder together name what `keela.lock` has a checksum for. Paths start in
  the folder, and nothing outside of it counts, not even through a link. One folder has one spelling, so it has one entry. Git still
  gets the whole commit, because not every server gives out less.
- **Nothing is ever checked out.** Git keeps one pack in an empty folder, lists its files, and gives the contents of those that Keela
  wants. Then the folder goes away. All files of a commit are kept in one file. Its name is a checksum of the address, the commit, the folder if there is one, and the
  checksum in `keela.lock`. So no name from a repository becomes a path on the computer: a link, `..`,
  `.git`, and two names that only some systems tell apart have nothing to reach.
- **What one repository gave never counts for another one.** `keela.lock` can come from a stranger, who could write the checksum of
  their own files beside the address of somebody whom you trust. Then those files are not here for that address, and what comes from it is
  compared. A program also asks again when a checksum in `keela.lock` changes.
- **Git has a limit for its memory,** because a server decides how long its answers are. On Linux, each process of Git can have 1 GB of
  addresses, and on Windows all of them together 1 GB of memory. macOS keeps no such limit, so there Keela looks ten times a
  second, and stops Git above 1 GB. It can have more for a moment.
- **`keela.lock` is never a link.** Keela would write through it into a file that is none of the project's.
- **Only the main file can import.** An import in a file of a repository is an error. All addresses of a project then stand where its owner
  reads them, and no stranger can add another one later.
- **A repository sees only its own files,** and an imported file is worked out like any other. It has no files, network,
  environment, clock, or models.

## Alternatives

- **A Git library in Rust.** It needs no Git, but puts much more code that reads hostile input into every copy of Keela, for a command
  that few people run each day. People with Git also have keys and known hosts that already work.
- **An address in each `use` line.** It repeats the commit, and two lines can name two of them by mistake.
- **A branch in the source, and the commit only in `keela.lock`.** Then the source does not say what it uses, and a missing file quietly changes it.
- **Fetching when it is needed.** It is more comfortable. Then opening the project of a stranger reaches an address of that stranger.
- **Imports inside of imports.** They need rules for two versions of the same repository, and a way to agree to addresses that come later. It is
  easier to allow them one day than to forbid them.
- **Running every command with the settings of the user, for the sake of the login.** They can replace the address, too.
- **Following redirects.** The address in the source would then not be the one that answers. The error says to use the new one.
- **The configuration of the user.** It can replace addresses and run programs, so the same command would do something else on each computer.

## What Would Reopen This

- Setups that build on each other are common, and copying them is a burden.
- Setups in very large repositories are common, and getting the whole commit for one folder takes too long.
