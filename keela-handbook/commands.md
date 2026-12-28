# Commands

How the command line of Keela behaves, for people and for the tools that call it.

| Command | Does |
| --- | --- |
| `keela check [FILE]` | Finds the mistakes in a program and every file it uses, without running it. Begins with `main.keela` unless it is given another file. Types are checked once every file can be read, and constants are worked out once the types are right. A setup is checked for what would not work, which `keela run` leaves out, because it installs nothing |
| `keela run [FILE]` | Checks a program, compiles it, and runs it from its `fn main()`. Begins with `main.keela` unless it is given another file |
| `keela run --memory MB` | Lets the values of the program take so much memory instead of 1000 MB |
| `keela run --allow` | Agrees to what the program asks for, without a question |
| `keela build [FILE]` | Checks a program, and puts it into one executable with everything it needs to run. A file without `main` that offers a setup gives [the files of its targets](#files-of-a-setup). Begins with `main.keela` unless it is given another file |
| `keela build --output PATH` | Chooses where the executable goes, instead of this folder and the name of the program, or the [folder for the files of a setup](#files-of-a-setup), instead of `build` |
| `keela build --system NAME` | Builds for another system |
| `keela build --target NAME` | Builds everything in a setup for one target, whatever it is for |
| `keela build --home` | Builds what a person has for all projects, instead of what one project has |
| `keela export TARGET` | Writes the setup that a target has in this project [as Keela source](#an-export), into `TARGET.keela` |
| `keela export TARGET --home` | Writes what you have for all projects |
| `keela export TARGET --output FILE` | Chooses the name of the file. One that is there already stays |
| `keela export TARGET --reviewed` | Writes it although some text looks like a secret, because you looked at it |
| `keela plan [FILE]` | Shows what [a setup would change](#a-plan) for the agents in this folder, and changes nothing. Begins with `main.keela` unless it is given another file |
| `keela plan --home` | Compares it with what you have for all projects |
| `keela plan --target NAME` | Plans everything in the setup for one target, whatever it is for, and leaves the other targets alone |
| `keela plan --overwrite NAME` | Plans to write a part anew [that somebody changed](#an-edit-outside-keela), and can be there several times. `keela apply` and `keela remove` take it, too |
| `keela plan --check` | Ends with 4 when [anything is not as the setup says](#in-a-script), and not with 0 |
| `keela plan --output FILE` | Keeps the plan, to apply exactly that later. It takes the place of another plan, and of nothing else |
| `keela apply [FILE]` | [Gives a setup](#an-apply) to the agents in this folder, after you agree. It takes `--home` and `--target` like `keela plan` |
| `keela apply --plan FILE` | Does exactly what a saved plan says, while everything is still the same |
| `keela apply --yes --allow --install` | Asks nothing: `--yes` agrees to the changes, `--allow` to what can run then, and `--install` to [the programs that come](#programs-that-a-setup-installs) |
| `keela remove [FILE]` | Takes the setup away again, after you agree, and leaves everything else. The file can be gone already. It takes `--home`, `--target`, and `--yes` |
| `keela explain [NAME]` | Shows what can stand in an agent and everything around it, such as `agent` or `agent.tools`, with what each field takes. Editors get the same with `--json` |
| `keela check --target NAME` | Compares the whole setup with one target, also what is for others. Every target that the source names still needs its plugin. Nothing is applied |
| `keela import add ADDRESS [FILE]` | [Brings in a Git repository](#an-import) at one commit, writes it into the source, and keeps its checksum in `keela.lock`. `--revision NAME` takes a tag, a branch, or a commit, and `--name NAME` chooses what `use` calls it |
| `keela import update NAME [FILE]` | Takes another commit of it, and writes the new ID into the source. It takes `--revision`, too |
| `keela import fetch [FILE]` | Gets what a project imports and is not on this computer yet, and compares it with `keela.lock` |
| `keela folder add FOLDER PATH` | Says that a folder of an agent in your home is [really somewhere else](#a-folder-somewhere-else) |
| `keela folder list` | Shows those folders |
| `keela folder remove FOLDER` | Takes a folder in its usual place again. It moves and deletes nothing |
| `keela secret add NAME PLACE` | Says that the value of a secret is [in a password manager](#a-password-manager), on this computer and for you alone |
| `keela secret list` | Shows which secrets come from a password manager, and from where. It asks none |
| `keela secret remove NAME` | Forgets where a secret is. Your password manager keeps it |
| `keela target add PLUGIN` | Installs a [target plugin](plugins.md#install-a-plugin) that comes with Keela by its name, or another one from a file, once you agree to trust it. `--sha256 HEX` takes only the file with this checksum, and `--allow` agrees without a question, also to replace another version |
| `keela target list` | Shows the installed plugins with their checksums, and the programs whose commands each can show you |
| `keela target remove NAME` | Removes a plugin, also a damaged one. What it wrote for a setup stays |
| `keela target test [--fixtures FOLDER [--record]] PROGRAM [ARGUMENT]...` | Tries a [target plugin](plugins.md), and says which requirements it meets |
| `keela fmt [PATH]...` | Lays out files in the one style of Keela, in place. Looks through this folder unless it is given files or other folders |
| `keela fmt --check` | Changes nothing, and lists the files that are not formatted |
| `keela version` | Shows the installed version |

## Permissions

A program that uses files, commands, or other hosts lists them in its [`allow`](language/permissions.md). Before it runs
for the first time, `keela run` shows the list and asks:

```text
▌ What main.keela May Do
├─ Read `notes`
└─ Write and remove `reports`

Allow this? [y/N]
›
```

A yes is kept for this file, in this folder, with this list, and for the places its paths lead to. When one
of them changes, or Keela itself is updated, it asks again. A path that leads somewhere else than it says is
shown with that place. The same goes for a command that is found somewhere else. When there are commands in the
list, the question says that they can do everything that you can.

Code from [an import](#an-import) can do the same as the rest of the program. So the question names each repository with its commit, and another
commit needs another yes.

After a no, the program does not run, the exit code is 3, and the next run asks again. The question goes to
standard error, also with `--json`. When standard input or standard error is no terminal, nobody can answer, so
the program does not run unless `--allow` is there. With `--json`, `stopped` says so.

## Executables

`keela build` makes one file that runs on a computer without Keela, a compiler, or a virtual machine:

```text
$ keela build tasks/clean.keela
Built clean for linux-x86_64, 4.6 MB.

▌ What It May Do Without Asking
└─ Write and remove `cache`
```

The list in `allow` is a part of the executable, which can do nothing beyond it. Only the commands it runs
can do whatever the person who started it can. Unlike `keela run`, it asks
nobody, as with any other program. Its paths begin in the folder where somebody runs it. Whoever can change
the file can change what it does, so get it from somebody you trust.

The systems are `linux-x86_64`, `linux-aarch64`, `macos-x86_64`, `macos-aarch64`, `windows-x86_64`, and
`windows-aarch64`. An executable begins with the runtime of its system, which is a file beside `keela`:

| File | For |
| --- | --- |
| `keela-runtime` | This system. It is installed together with `keela` |
| `keela-runtime-NAME` | Another one, such as `keela-runtime-macos-aarch64`. [Each release has it](install.md#build-for-other-systems) |

On Windows, and for it, these names end in `.exe`. `keela build` says so when a runtime is missing, belongs to
another version, or is for another system, and then it makes nothing.

The folder for `--output` has to be there. Windows runs only a file whose name ends in `.exe`, which
`--output` does not add.

A file that is there already is replaced only when Keela built it. Building the same program again gives the
same file.

## Files Of A Setup

A file without `main` that offers a [setup](language/setups.md) builds the files that its targets read, so you can look at
them, commit them, or copy them yourself:

```text
$ keela build team.keela
▌ Files
├─ paper/.paper/reviewer.md
└─ paper/.paper/settings.json, shared

Built 2 files into build. No agent reads them there.
Copy what is in build/paper into the folder of a project for Paper.
A shared file has only what the setup adds. If you have one, add it there instead of copying over it.
build/paper/.paper/settings.json needs the value of `TICKETS_TOKEN` where it says `${TICKETS_TOKEN}`.
```

- **They work without Keela.** They are what the target reads anyway, and the same setup with the same plugins gives the same files.
- **They have no secrets.** `${NAME}` stands where the value of a secret belongs. Some agents fill it in themselves. For
  the others, write the value into your copy, and never commit it.
- **Nothing changes for an agent.** Keela refuses a folder in a place that an installed target has for its setup: in this
  project, in one that has the folder inside, or in your home folder. So a project inside of such a place needs an
  `--output` elsewhere.
- **Another build replaces the last one.** `keela-build.json` lists what Keela made, and only that is removed. Files of your
  own stay. When you changed a file that Keela made, or its target is no longer installed, it stops before it
  changes anything.

A file with `main` is built into an executable, also when it offers a setup. Add `--target` to build the setup.

## Exit Codes

Every command uses the same ones:

| Code | Means |
| --- | --- |
| 0 | All is well |
| 1 | The source has mistakes, a plugin misses a requirement of `target test`, `fmt --check` found a file that is not formatted, or a program ended with a failure |
| 2 | The command was called in a wrong way |
| 3 | A file could not be read or written, a plan has something in its way, nobody agreed to what a program asks for, to a change, or to trust a plugin, a saved plan is not right any more, a plugin is missing or not what was installed, a password manager has no value in a place, an export has a text that looks like a secret, its output had no place, or the runtime for `keela build` is not there, so the work is not complete |
| 4 | Only with `keela plan --check`: something is [not as the setup says](#in-a-script) |

## An Export

`keela export` turns the setup that you have into source, to share it, keep it, or use it with another target:

```text
$ keela export paper
▌ Left Out
└─ .paper/stamp.txt
   └─ Only the agents are read

Exported 1 part of the setup of Paper into paper.keela.
It is not all of it. The file says what is missing, too.
It has no value of an `environment` or of `headers`. Whoever uses it needs one for `TICKETS_TOKEN`.
Read it before you share it: only you know what is private in it.
```

- **It only reads.** The plugin gets the files that its target says it reads, and nothing of them is changed. A link that leads out of the
  project or your home folder is not followed.
- **What is missing is named**, by the command and in the file itself. That is what the plugin cannot say in Keela, and files
  that are too large, too many, or no text. The settings of the target come first, and the many files that can be inside of a folder last.
  A setup with more than 2,000 parts is refused.
- **Each value in `environment`, in `headers`, in the `token` of a channel, and in the maps that only the target knows becomes a name**, as in `secret("TICKETS_TOKEN")`, whether it is a secret or not.
- **Other text is searched for secrets**: keys of well-known services, passwords, private keys, and long random words. Keela shows
  where, but never the text, and asks before it writes. Without a terminal, it writes nothing unless `--reviewed` is there.
  No search finds everything, so read the file before you share it.
- **The source is checked before it is written.** It is formatted, passes `keela check`, and says the same as what the plugin found.
- **No message of Keela quotes your files.** What a plugin says about them is shown, unless it looks like a secret.

## A Folder Somewhere Else

Many people keep the folders of their agents in a repository with their settings, and have a link in the usual place. Keela follows no
link when it writes, because a link can come from somebody else and can change. So say once where the folder really is:

```text
$ keela folder add .claude ~/dotfiles/claude
▌ Folders
└─ .claude
   └─ /home/ada/dotfiles/claude

Keela reads and writes there when a setup with `--home` has something in .claude.
```

- **It is for your home, on this computer.** A linked folder in a project is refused as before. A setup says nothing about it.
- **The plan shows the real folder** in a group of its own, as in `.claude is /home/ada/dotfiles/claude`.
- **It also helps with a variable** such as `CODEX_HOME`, by which an agent has its folder somewhere else. When one is set and leads away from
  where Keela writes, `keela plan --home` warns you, with the command that you need.
- **Keela only notes it.** It makes no link, and moves nothing. When the link leads somewhere else one day, or the folder
  itself becomes a link, the plan says so and stops, because somebody else could have done it.
- **First take away what Keela has there,** with `keela remove --home`, before you name another folder. Nobody would find it again.
  When you moved the folder yourself, with all that is in it, name the new place at once.
- **Only a whole folder can be named.** A file that is a link stays refused. A link further inside, as that of a single skill, is refused until you
  name it, too. Such a link can come with something that you downloaded, so look where it leads first.

## A Password Manager

A secret does not have to be in an environment variable. Say once where it is:

```text
$ keela secret add TICKETS_TOKEN op://Work/Tickets/token
▌ Secrets
└─ TICKETS_TOKEN
   └─ op://Work/Tickets/token

It has a value there. Every setup that names `TICKETS_TOKEN` gets it from there now, unless an environment variable with that name has one.
```

| Password Manager | Place | Keela Runs |
| --- | --- | --- |
| [1Password](https://www.1password.dev/cli/reference/commands/read) | `op://VAULT/ITEM/FIELD`, as 1Password copies it for you | `op read` |
| [Bitwarden](https://bitwarden.com/help/cli/) | `bitwarden://ID`, with the ID of an item, for its password. `bw list items --search tickets \| jq '.[] \| {id, name}'` shows the ID, and no password | `bw get password` |
| [pass](https://www.passwordstore.org) | `pass://work/tickets`, for the first line of that entry | `pass show` |

- **The place is noted on this computer, for you alone,** and is in no setup. A setup can come from somebody else, who would otherwise choose
  what is read out of your vault. Each person on a team says for themselves where a secret is.
- **The value is noted nowhere** but in the file of the agent that needs it, as before. No plan, record, or error has it.
- **An environment variable with the same name comes first,** for a computer without a vault or for a single command. An empty one does not count.
- **Keela asks for it at each plan and apply,** because it compares what an agent has with what it should have. Each secret is asked for
  once in a command, and your password manager decides whether you have to unlock it. It has two minutes for that.
- **A secret that Keela used in the same place before,** as for another setup, is asked for only when a plan shows something that could have it,
  such as an edit or a command for you. When that fails, all of it is covered, and the plan says why.
- **Its tool has to be installed and signed in,** and it has no terminal to ask in. For Bitwarden, unlock the vault first and set
  `BW_SESSION` as `bw unlock` says. It gives what this computer has, so run `bw sync` after a change elsewhere. For pass, `gpg` needs a
  window for its question, or `export GPG_TTY=$(tty)` in a terminal. pass is a script for Bash and does not start on Windows.
- **When there is no value, the plan says why** and is still there to read. Nothing can be applied until it has one.

## An Import

A project can use files of [another repository](language/modules.md#another-repository). `keela import` is the only command that gets them:

```text
$ keela import add https://github.com/ada/setup --revision v1.2 --name ada
Asking https://github.com/ada/setup
Fetching https://github.com/ada/setup at 3f2a91c04d5be86f7a10c2d3e4f5061728394a5b
▌ Imported Code
└─ ada
   ├─ Comes from https://github.com/ada/setup
   ├─ Is at 3f2a91c04d5be86f7a10c2d3e4f5061728394a5b, refs/tags/v1.2 now
   ├─ Has team/reviewer.keela, team/style.keela
   └─ sha256 6c84e9645f98f77ee913833f2e6856d6a2641ae7aa0ad2ecdb128929d1a387dd

It is in main.keela now. Use something from it as in `use ada.team.reviewer.NAME`. Share keela.lock with your source.
```

Then take what you want from it, and look at the plan as for a setup of your own:

```keela
use ada.team.reviewer.reviewer

pub const team = [reviewer]
```

- **It needs Git,** and nothing else does. Without `--revision`, it takes the branch that the repository shows first.
- **The source has the whole ID of the commit.** A tag that moves changes nothing for you, until you run `keela import update`.
- **`keela.lock` has the checksum of what was fetched.** Commit it with your source. When the same commit ever has another checksum,
  Keela refuses it, and nothing in `keela.lock` changes. An entry that no source names any more does no harm, and you can remove it.
- **You can check it yourself.** It covers every Keela file that a `use` can name, in the order of the names:
  `sha256sum team/reviewer.keela team/style.keela | sha256sum`.
- **Other files are left out,** and those that end in `.keela` are named: links, other repositories inside of it, files in Git LFS, names that no
  `use` can have, and what is no text.
- **Every other command works with what is here.** It compares what is here with `keela.lock` each time. When something is missing, it says which
  command gets it. After you get a project from somebody else, that is `keela import fetch`.
- **Nothing from the repository runs,** no hook and no filter. Git gets fixed settings, and yours do not count.
- **It takes a folder, too:** `--folder setups/review` brings in only that one, and paths start there. The checksum covers the files in it, and
  two folders of one repository are two imports.
- **It asks nobody for a password,** and [a private repository](#a-private-repository) works with the login that Git has. A proxy comes from
  `HTTPS_PROXY`.
- **It has limits:** 1,000 Keela files with 8 MiB, 100 MB for the whole repository at that commit, 1 GB of memory for Git, and two minutes for each step.

`keela plan` begins with the repositories that a setup uses. Read what [it can do then](#a-plan) as carefully as for a
file that somebody sent you.

[How Keela imports](decisions/imports.md) has the reasons.

### A Private Repository

- **With `https://`, Keela takes the login that Git has saved.** A [credential helper](https://git-scm.com/doc/credential-helpers) has to
  have it, such as the keychain of your system, or the one that `gh auth setup-git` sets up. Then `git ls-remote ADDRESS` asks you once, and
  the helper keeps the answer. Keela does not read `~/.netrc` and starts no program that asks. It needs Git 2.31 or later for this.
- **Only a server that asks gets it.** Keela tries without a login first, so a public repository never hears who you are. Then it runs
  `git credential fill` with your settings, and your helper decides what belongs to this address.
- **Keela keeps and shows none.** The login stays in memory and goes to Git for this one command. It is in no file and no argument of a program,
  and what a server sends back is not shown when the login is in there. Your helper can still ask you to open the keychain.
- **With `ssh://`, it takes a key that your agent has,** and a server that your computer knows already.
- **An address with a password or a token is refused,** and never shown, because everybody who gets the source could read it.

## A Plan

`keela plan` compares a setup with what its targets have now:

```text
$ keela plan team.keela
▌ Paper
├─ + add .paper/reviewer.md
└─ ~ change .paper/settings.json, `servers.tickets`, gets `TICKETS_TOKEN`

▌ What Can Run Then
└─ ~ change server `tickets` for Paper
   ├─ Runs `tickets serve`
   └─ Before: runs `tickets`

1 to add, 1 to change, 0 to remove in /home/ada/shop.
Nothing is changed yet, so do it with `keela apply team.keela`.
```

- **It changes nothing,** and asks no agent and no model. Only the plugins of the targets run.
- **Each agent has a tree of its own.** When several parts of one file change, they stand below that file. The file itself has no mark then, because
  it can have more than what Keela puts there.
- **Read `What Can Run Then` first.** It has every hook, MCP server, permission, option of a target, and skill with files that the setup adds or changes.
  A command in it can do everything that you can.
- **What you wrote stays.** Everything of yours in the way is named at once, and then there is nothing to apply until you settle it. What is
  not in the way is left alone. When something else in the same file was changed outside Keela, the plan says how much, and shows it once
  nothing is in the way.
- **It says what to do with an entry in the way.** When the setup has all of it, as after an export, remove it from the file. When not, the
  plan has the names of what the setup lacks or has something else for, at most five of each and never a value. The terminal shows 40 things
  in the way, and `--json` all of them.
- **What you changed after Keela wrote it stays, too,** and is [a change of its own](#an-edit-outside-keela). It does not hold up the rest.
- **A secret gets its value from the environment variable with its name,** or from [a password manager](#a-password-manager). The plan names each entry that gets one, and never
  shows a value. Without one, it says which is missing. The plan is still there to read, with exit code 0, and cannot be applied yet.
- **What a setup no longer has is removed,** when it is still as Keela wrote it.
- **A link is not followed.** When a target's folder is one, Keela says so and stops. In your home, you can say that it is
  [the right one](#a-folder-somewhere-else).

- **``Warning: there is no `openclaw` here``** comes with the official command that installs it. Keela does not run that one, because it is a script from the network without a checksum.
- **`Warning: A hides B`** names a file of yours that the agent reads instead of one that the setup writes. Keela only looks whether it is there. With **`A is new`**, it is the other way around: the
  setup brings A, and the agent stops reading your B.
  Nothing is held up, and `--check` does not count it, but the setup does nothing there until you move that file away.
  When Keela wrote it for a setup, the warning names that setup, because you have to take it out there.
- **A warning about a secret** names a file that gets one and that more people can get to than you may think: Git has it already or does not ignore it, or others on
  this computer can read it. It says what to do, comes with each plan until that is done, and holds nothing up. Keela only asks Git, and changes neither `.gitignore`
  nor the rights of a file that it did not make. Without Git, or on Windows for the rights, there is nothing to say. When a
  file is still not ignored after that, a rule with `!` wins, and `git -c core.fsmonitor=false check-ignore -v` with the file names it. When
  Git is there and cannot read the repository, such as one of another owner, the warning says so.

[How Keela plans](decisions/plans.md) has the reasons.

### What Is Left To You

Some agents take a file only with a command of their own, or read it only when they start. When Keela [does not do that itself](#programs-that-take-a-file), the plan, and the apply after it, say what is
yours to run, in which folder, and why:

```text
▌ Left To You For Paper
└─ paper restart
   ├─ When: After the change
   └─ Why: Paper reads its servers only when it starts

Run them in /home/ada/shop, because Keela runs none of them.
A command can take a whole file, also what others wrote into .paper/settings.json.
```

- **They show when something changes for the target.** `keela plan --commands` shows them at any time, for instance when you did not get to it.
- **They wait until everything is as the setup says.** A command takes what is in the file, so as long as an edit outside Keela stays there,
  or a secret has no value, you only read that something is left to you later. The same goes for an edit in a part of another setup in the
  same file, and Keela names that setup.
- **Some take back an earlier one.** When a file goes that you ran a command for, such as the one of a schedule in OpenClaw, you see once more what is left to you. An
  edit does not hold this back.
- **What Keela did not write is not looked at.** That is also an edit that `keela remove` left behind,
  because it is yours then. So look at the file itself before you run a command that takes all of it.
- **They come from the plugin, and Keela checks their form.** Each is one program that `keela target add` showed you, with plain words, so
  there is no second command in it, no shell that Keela knows, and nothing that looks like a secret. Keela does not know what the program
  does with these words. A plugin that named `rm` or `curl` can show a command that deletes or overwrites a file, so read each one before you run it.

### Programs That A Setup Installs

With `version` in the block of a target, Keela also brings its program, for all of your projects:

```keela
pub setup machine {
  targets = [paper]
  paper { version = "1.4.0" }
}
```

```text
$ keela plan --home machine.keela
▌ Programs, For All Of Your Projects
└─ + install Paper 1.4.0 as /home/ada/.local/bin/paper
   └─ From releases.paper.example, with the SHA-256 that its release names. You call it with `paper`

1 program to install.
No file to change.
Nothing is changed yet, so do it with `keela apply machine.keela --home`.
```

| You Write | It Means |
| --- | --- |
| `version = "1.4.0"` | Exactly this one, also when a newer one is there. Once it is there, Keela needs no network |
| `version = "latest"` | The newest one at each plan and each apply. The plan names its number, and a saved plan installs that one |
| No `version` | Only settings. A program that Keela installed stays until the setup is removed or no longer names the target |

- **It needs `--home`,** because two projects could want two versions of one program.
- **All or nothing.** Keela downloads and checks every program first, and has it say its version. Only then do they get their places, and the settings
  come last. When one of them does not arrive as it should, nothing changes.
- **Installing has a question of its own.** A script needs `--install`, so one from before never begins to install something.
- **A program of somebody else** is fine when its version is right. For another version, the plan warns. When it is in the folder where Keela puts commands, it moves aside, and comes back
  when Keela removes its own. Anywhere else, it stays, and `~/.local/bin` has to come first in `PATH`, or Keela stops. A script needs `--replace paper` for both.
- **Some programs change their version only by themselves,** such as Krabb, which keeps a way back. Keela installs one where there is none. For another version, the plan names the
  command that you run, and `--check` ends with 4 until then.
- **A program that takes a file** gets it right after it was installed, in the same apply. When it finds settings from before, it keeps them, and the next plan shows what would change.
- **What runs goes on.** After an update, the version before stays on the disk until the next one, so that an open session still finds its helpers. Start it again to
  get the new one.
- **`--files-only`** leaves all of this out.
- **`keela remove` takes away what Keela installed,** as soon as no other setup wants it and it does not run. When it cannot say whether it runs, the plan tells you. What the program wrote itself stays, such as a login.
- **It never changes the files of your shell.** When `~/.local/bin` is not in `PATH`, it shows you the line to add.

Where a program comes from is [up to its plugin](plugins.md#where-the-program-comes-from), and `keela target add` shows it. A setup can only choose the version. The checksum comes from the same
source, so it finds a broken download, and not a source that somebody took over.

### Programs That Take A File

Some programs keep their settings themselves, and take a file only through a command. When their plugin [says how](plugins.md#a-program-that-takes-a-file),
Keela does that, too. The plan shows everything that will happen, and one yes is for all of it:

```text
▌ What Krabb Does Then
├─ It is 0.2.0
├─ Its settings are in /home/ada/.krabb
├─ The program is /home/ada/.local/bin/krabb
├─ It is set up already, and not by Keela. This takes over: Krabbfile takes the place of all its settings
├─ Another value for `channels.telegram.owner` and `model`
├─ Not in the file, so Krabb decides what becomes of `name` and `update`
├─ Keela keeps a copy of its settings first
├─ It starts again, which ends what it does at that moment
├─ This is your own Krabb, so the change holds outside of /home/ada/shop as well
├─ Keela runs: /home/ada/.local/bin/krabb backup create --json
├─ Keela runs: /home/ada/.local/bin/krabb import --path /home/ada/shop/Krabbfile --yes --force --json
└─ Keela runs: /home/ada/.local/bin/krabb service restart
```

- **A plan runs only what looks:** the commands that say how the program is, what it has, and whether it would take the file. `keela target add` showed you each.
- **Only names show, and no value.** What Keela remembers about each setting is a salted checksum.
- **It looks once more right before the change.** When anything is different by then, nothing is changed.
- **Whatever it takes is new to it,** also when the file was there before Keela. So hooks, servers, permissions, and options show, and a script needs `--allow`,
  until the program was seen to have them from Keela.
- **It gets what the setup says, and nothing else.** When its file has more, such as an entry of your own, the plan names that, and nothing changes until it is
  in the setup or out of the file.
- **Keela only runs a program that nobody else could have put there.** It refuses one from the folder of the setup or a repository around it, such as
  `node_modules/.bin`, and one that is, or is linked, in a place that other people of this computer can write to. On Windows, it cannot see the latter. The
  program finds others only in such folders of `PATH`, too. A saved plan is only for the program with this path and this content.
- **Without a repository, Keela only knows the folder of the setup.** So keep `PATH` free of folders that came in an archive with it.
- **When the program fails, the files stay.** The exit code is 3, and the next `keela apply` goes on from there. When it only did not start again, that is all
  that the next one does. A program is only of this setup once Keela saw all of it there. When it lacks something then, Keela names that, and the exit code is 3, too.
- **To bring back what was there,** run a command that `keela apply` shows: one for what was there before Keela, which stays the same for good, and one for what was
  there right before the last change. Keela keeps a copy before each replacement, and never writes over one. The commands are for the usual shell of your system, which is
  PowerShell on Windows.
- **A program that is not here, or that Keela must not change,** such as a version that would lose something, does not hold up the files. The plan says why, and
  shows the commands that are left to you.
- **`--files-only`** neither installs, asks, nor changes a program. The commands are left to you then.

If you know Terraform, most of this is the same: one plan, one yes, and what exists without being in the state is not taken over silently. Three things are different:

| | Terraform | Keela |
| --- | --- | --- |
| Something that somebody else set up | Needs an import of its own | The plan says that it takes over, and your yes at a terminal is for that, too. `--yes` alone is not, so a script needs `--replace krabb` once |
| A change outside | The next apply undoes it | It [stays until you name it](#an-edit-outside-keela), as with `--overwrite krabb:model`, because people change these settings by hand. As long as it stays, the program takes nothing, because it would take the whole file |
| Taking it away | Removes what it made | `keela remove` removes the file and leaves the program, because its settings and conversations are more than what Keela gave it. It says where the copy is |

### An Edit Outside Keela

Before Keela changes or removes something, it checks that it is still as Keela wrote it. When somebody changed it, the plan shows
the edit as `drift`, and leaves it alone:

```text
$ keela plan team.keela
▌ Paper
├─ ! drift .paper/reviewer.md
│  ├─ - Be brief.
│  └─ + Be kind.

└─ ! drift .paper/settings.json, `servers.tickets`
   ├─ - tickets.environment.TOKEN = [not shown]
   └─ + tickets.environment.TOKEN = "${TICKETS_TOKEN}"

0 to add, 0 to change, 0 to remove in /home/ada/shop.
2 files are not what the setup says: 2 things were changed outside Keela, and stay as they are.
Move the edit into the setup, or overwrite it with `--overwrite .paper/reviewer.md`.
Move the edit into the setup, or overwrite it with `--overwrite .paper/settings.json:servers.tickets`.
```

- **`-` is what is there, and `+` what the setup has.** To keep an edit for good, move it into the setup. Then it is no drift any more.
- **Only its name overwrites an edit,** as in `--overwrite .paper/reviewer.md`, or your yes when `keela apply` or `keela remove` asks about it
  in a terminal. `--yes` does neither: it leaves the edit alone and does the rest, with exit code 0. A name that no edit has is a mistake, and
  nothing is changed. So is one that means two parts, as `a.b.c` does when a key has a dot in it.
- **Nothing new goes into an edit.** When the setup no longer has a part that somebody changed, and has something new for the same place,
  the plan stops there. Move the edit away, or overwrite it.
- **An edit in a part that the setup no longer has stays, too,** and every plan names it. Put the part back into the setup with the edit, or
  remove it by hand or with `--overwrite`. To have it for yourself, move it out of the file, run `keela apply`, and put it back. `keela remove`
  leaves such edits to you as well, with `--target` those of one target.
- **Of a text that the setup no longer has, a plan only says how long it is.** A secret can be in it that Keela does not know any more. Look into
  the file before you remove it.
- **What an edit holds up is asked about again.** When the setup has something else for a part that stays, Keela cannot say whether the
  hooks, servers, and permissions that are new since then are there. The next change for that target shows each of them as one that
  `can be there already`, and needs your yes or `--allow` again. What goes away or changes says that an edit `can still do what it did`.
- **A saved plan keeps your choice.** When the file is different by then, the plan is not right any more.
- **A value is only shown where the setup has one that is no secret.** Everything else is `[not shown]`, also what follows a name such
  as `password` or `--token`, and a line that looks like it has a secret. When a secret of an entry is not where Keela wrote it, or has
  another value there, no value of that entry shows. No search finds everything, so look before you share a plan.
- **A difference is short.** It has at most 40 lines of 200 letters, and says how much is left out. What would steer a terminal or cannot
  be seen shows as its number, such as `\u{1b}`, and a row of more than 8 blanks says how many they are.
- **An item of a list has no name.** When one is not there as Keela wrote it, and the list has another that Keela does not know,
  that can be the same one with an edit. Then Keela adds nothing, so a hook does not run twice. With `--overwrite`, it adds its own beside it.
- **What you deleted comes back.** The plan shows it as something to add, `because somebody deleted it`, and the end says how much of
  that there is.

### In A Script

`keela plan` and `keela apply` end with 0 when they did what you asked, also when an edit stays. To find out whether something is not as the
setup says:

- **`keela plan --check`** ends with 4 then, and with 0 when all is as the setup says. It shows the same plan, and `ok` is false with `--json`.
  1, 2, and 3 mean what they mean without it. Something in the way is still 3.
- **`planned.differs`** in the JSON of `plan`, `apply`, and `remove` says the same without another exit code. It is there whenever `planned` is.

Something to add, to change, or to remove counts, and so do an edit that stays, something that was deleted, and something in the way. After an
apply, only an edit that stays is left. What the setup says nothing about does not count, such as an entry of your own in a shared file.
An edited item of a list counts once when the setup has it no more, because it has no name. It is yours after the next apply.

## An Apply

`keela apply` shows the same as `keela plan`, and asks. When something new can run or be reached then, it asks once more:

```text
Make these changes? [y/N]
› y

Let hook `format` and server `tickets` run or connect with your rights? [y/N]
› y

✓ Gave the setup `team` to Paper, with 3 added.
```

- **The second question is short,** because the list is right above it. Where the plan left out a part of a long command, all of it shows again.
- **A no is the end.** Nothing is changed, and the plan does not show a second time.

- **It does all of it or nothing.** When a file cannot be written, Keela puts the others back. After a power cut, the next
  `keela apply` or `keela remove` does that first.
- **In a script,** nobody can answer. `--yes` agrees to the changes, `--allow` to what can run, and `--install` to programs that come. Without them, nothing changes
  and the exit code is 3.
- **With a saved plan,** the first question is answered already. Keela refuses it when the setup, a plugin, a secret, one of the
  files, or a program is different.
- **Applying it again changes nothing,** and asks nothing.
- **`keela remove` takes away what is still as Keela wrote it,** with the folders that it made. What you changed since stays, and
  is yours, unless you [overwrite it](#an-edit-outside-keela).

A project's files can be read by whoever gets the project. When an entry gets a secret there, keep that file out of version control,
or use `--home`. `keela plan` warns when Git would take it.

[How Keela changes files](decisions/applies.md) has the reasons.

## Output

What belongs together is a group with a title, and what there is more than one of is a tree. `✓` is for what is done. The end says where you are, and
what you can do next. [COPYWRITING.md](../COPYWRITING.md#terminal-text) has the rules, and [DESIGN.md](../DESIGN.md#terminal) the colors.

The result goes to standard output, and what kept a command from its work to standard error. Colors
follow the terminal, also those of mistakes. `NO_COLOR=1` turns them off, and `CLICOLOR_FORCE=1` keeps them in a pipe. No
meaning is only in a color.

What a program prints goes to standard output as it is, and what Keela says about its end to
standard error. When nobody reads the output any more, as with `head`, the program ends quietly.

Each mistake has a code, which [Errors](errors.md) explains.

## JSON

With `--json`, every command prints one line of JSON to standard output, also when it fails. Only a
command that was called in a wrong way prints plain text, to standard error.

```json
{
  "version": 1,
  "command": "check",
  "ok": false,
  "complete": true,
  "errors": [
    {
      "code": "K301",
      "message": "expected a String, found an Int",
      "help": "Put it into a string, as in `\"{...}\"`",
      "file": "main.keela",
      "start": { "line": 1, "column": 19 },
      "end": { "line": 1, "column": 20 },
      "explanation": "https://github.com/krabblab/keela/blob/main/keela-handbook/errors.md#k301"
    }
  ]
}
```

| Field | Holds |
| --- | --- |
| `version` | The version of this format. It changes when a field goes away or gets another meaning, and not when one is added |
| `command` | The command that ran |
| `ok` | Whether the exit code is 0 |
| `complete` | Whether everything was looked at. It is false when types were not checked yet, when a file could not be read or written, and when there can be more than the 100 mistakes |
| `errors` | At most 100 mistakes for each program or file, with lines and columns that count characters from 1. `help` can be `null`, and so can `start` and `end` when the error is about a whole file. For `run`, the failure that ended the program is one of them |
| `stopped` | Only when something without a place in the source kept the command from its work: the reason |
| `changed` | Only for `fmt`: the files it formatted, or would format with `--check` |
| `built` | Only for `build`, once it worked: the `file`, its `system`, its size in `bytes`, and what it `allows`, in words for people |
| `keela`, `language`, `protocol`, `state` | Only for `version`: the version of Keela, and the numbers of the language, of the [protocol for plugins](plugins.md), and of the [record of what Keela owns](decisions/ownership.md) |
| `explained` | Only for `explain`: what was asked for, and what can stand `inside` of it |
| `generated` | Only for `build` of a setup: the `folder`, its `files` with their `target`, their `path`, and whether they are `shared`, the `secrets` with the `path` of the file that needs each, and what is `left` because it names no target |
| `planned` | Only for `plan`, `apply`, and `remove`: the folder as `root`, the `folders` in it that are [somewhere else](#a-folder-somewhere-else), whether everything is `done`, whether something `differs` from [what the setup says](#in-a-script), the `imports` that the setup uses, the `changes` with their `action`, `target`, `path`, `section` or `key`, the `secrets` that each gets, and `deleted` when somebody deleted what is added again, what is `hidden` with its `target`, its `path`, the file that it is hidden `by`, whether that one is `new` with the setup, `why`, and the `setup` that Keela wrote that file for, each file with a secret that is `exposed`, with its `path`, the `folder` whose repository it is about (empty for the one of `root` or around it, and the folder that is somewhere else for one around that), and `to` whom (`git` when the repository has it, `next_commit` when Git does not ignore it, `unknown` when Git cannot read the repository, `computer` when others there can read it), each folder that `strayed` with its `target`, the `variable`, the `folder`, whether that is a `file` beside one, and the `path` where the agent looks, each program that is `absent` with its `target`, the `program`, the `command` that installs it, and the `page`, the `commands` [left to you](#what-is-left-to-you) with their `target`, `words`, `why`, `when`, the files that are `shared` with others, and whether they are `due` (one with the value of a secret has only its `target`), the `drift` with the same fields for each part that somebody changed, the `name` that `--overwrite` takes, whether it is `overwritten`, the lines of the `diff`, and how many `more` there are, the `abilities` that are new, different, or gone, with `unsure` when an edit that stays leaves open what is there, how many parts are `unchanged`, what is `left` alone and what `conflicts`, both with the reason `why`, the secrets whose value is `missing`, `why` a password manager did not give those that are `unread`, the `programs` that [take a file](#programs-that-take-a-file), what `installs` with it, and the `file` that keeps the plan. Each of the `installs` has its `action`, `install`, `remove`, or `leave` for one that you update yourself, its `target`, and its `version`. One that comes has more in `install`: whether the setup wants the `latest`, its `sha256`, the host that it comes `from`, its `path`, its `commands`, the program `before` with its `path`, its `version`, and whether it is of `keela`, what `moves` aside, the setups that have it `shared`, whether it `may_go_back` because the one before is gone and could have been newer, and whether its folder is `found` in `PATH`. One that goes has `unsure` when nobody can say whether it runs. Each program has its `target`, what Keela `does` with it (`take`, `replace`, `settle` when only its note is missing, `restart`, `nothing`, `leave`, or `stop`), the reason `why` for the last two, how the `program` is, the `path` of the program itself, whether it `takes_over` and `from` which setup, the settings that become `different`, the `others` that the file does not name, the `edits` with the `name` that `--overwrite` takes, and the commands that it `runs` |
| `exported` | Only for `export`: the `file`, whether it is `partial`, `what` is `left` out and `why`, the names of the `secrets` that whoever uses it needs, and the `place` of each text to `review`, with the reason `why` |
| `imported` | Only for `import`: each repository with its `name`, its address as `git`, its `revision`, its `folder` when it has one, and its `sha256`, the `reference` that somebody asked for, the commit `before`, whether it was `fetched` just now, its `files`, and what is `left` out. When nothing was fetched, `left` is not there |
| `folders` | Only for `folder`: each `folder` by its usual path, and the real `path` |
| `secrets` | Only for `secret`: the `name` of each and the `address` where it is, and never a value |
| `omitted` | Only for `check`, `build`, `plan`, and `apply`, when there is something: `what` each `target` leaves out: what it has nothing for, although the setup is fine without it, and [limits of another target](language/setups.md#what-only-one-target-has) |
| `targets` | Only for `target add` and `target list`: the `name`, `title`, `version`, and `sha256` of each plugin, the file it came `from`, the `programs` whose commands it can show, the commands that Keela `runs` for it, and what it `installs`, with the `commands`, where they come `from`, and the only `hosts` that Keela asks for them |
| `available`, `updates` | Only for `target list`: the names of the targets whose plugins come with Keela and are not installed, and of those that it now has in another version |
| `replaced` | Only for `target add`: the same for the other version that it took the place of |
| `requirements` | Only for `target test`: each one with its `name`, whether it is `met`, and the `failure` |

With `keela run`, this line comes last, after what the program printed.

## Cache

`keela run` keeps the compiled code of the last 50 programs in the cache folder of the user, so running one
again starts at once: `$XDG_CACHE_HOME/keela` or `~/.cache/keela` on Linux, `~/Library/Caches/keela`
on macOS, and `%LOCALAPPDATA%\keela` on Windows. Only the user can open the folder. It also
holds what the user allowed programs to do, and the files of [imports](#an-import). It can be deleted at any time, and then Keela asks again.

## Style

`keela fmt` decides about the space in a line, how far it is indented, empty lines, and commas at
the end of a line. Where a line ends is up to the author: nothing is wrapped or put together. The
result always means the same, which Keela checks before it writes a file, and formatting it again
changes nothing.

```keela
fn total(prices: List<Int>) -> Int {
  var sum = 0

  // What a bracket opens is indented by two spaces.
  for price in prices {
    sum = sum + price
  }

  return sum
}
```

- A brace opens on the line it belongs to, and `else` follows its closing one.
- A list with its closing bracket on a line of its own has a comma after the last entry. Between
  braces, a line ends its entry, and has no comma.
- A line that goes on with the one before is indented once more, except after an operator in
  parentheses of its own.
- A body closes where its statement began, however many lines a condition takes.
- Comments stay where they are, and several empty lines become one.

A file with a mistake is left as it is. In a folder, so are hidden folders and links. A link that is
named itself is followed, and what it points to is formatted.

A file is replaced at once and keeps its permissions and its owner. One with several names is
written in place instead, and so is one whose owner cannot be kept or whose folder takes no new file.

## Privacy

Keela sends nothing anywhere and has no telemetry. A test runs the commands without a network, and
the code may open a connection in one place only. Three things need the network:

- `keela import` starts Git, which asks the address that you gave it. It sends [your login](#a-private-repository) only to a server that asks for one.
- `keela plan`, `keela apply`, `keela remove`, and `keela secret add` start the tool of [your password manager](#a-password-manager) when a secret comes from there, and that can ask its maker.
- `keela plan` and `keela apply` ask the hosts of a plugin when a setup has a `version` that is not there yet, or `"latest"`. A host learns your address and which version you
  want, as with every download, and nothing about your setup.
