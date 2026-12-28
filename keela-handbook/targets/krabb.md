# Krabb

The plugin `keela-plugin-krabb` sets up [Krabb](https://github.com/krabblab/krabb), for one project or for you. A setup names it as `krabb`. It
writes a `Krabbfile`, and `keela apply` has Krabb import it. Everything here is for Krabb 0.1.4.

> [!WARNING]
> **`krabb import --force` replaces the whole configuration of Krabb**, also what no setup can say. In 0.1.4, it forgets every command that you
> always allow and the token of every remote client. So Keela only fills an empty Krabb 0.1.4, and leaves one that is set up to you. Read
> [Import It Yourself](#import-it-yourself) before you run it.

## Get The Plugin

No release has it yet, so build it from this repository and install the file:

```bash
cargo build --release --package keela-plugin-krabb
keela target add target/release/keela-plugin-krabb
```

Keela then says that it shows you commands of `krabb`, and it can show none of another program. It also lists each command that Keela can run itself.

## Install Krabb

With a `version`, and with `--home`, the setup also [brings Krabb](../commands.md#programs-that-a-setup-installs), and gives it the file right away:

```keela
pub setup machine {
  targets = [krabb]
  model = "gpt-5"

  krabb {
    version = "latest"
    provider = "openai"
    preset = "standard"
  }
}
```

- **It is the archive of the official release,** from `github.com/krabblab/krabb`, for Linux with glibc (so not for Alpine), macOS, and Windows, each on x86-64 and ARM. You call it with `krabb`, and it starts `krabb-daemon` itself.
- **Keys and logins stay yours.** Run `krabb plugin setup` with the name of your provider for its key, and `krabb service install` when it should always run.
- **Another version comes with `krabb update`,** because Krabb keeps a way back then. Keela only installs it where there is none. When yours is older than your setup says, the plan names the command. Krabb does not go back to an older version.
- **A Krabb that is there stays,** also when somebody else installed it. When it finds settings from before, it keeps them, and `keela plan` shows what would change.
- **`keela remove` takes only a Krabb away that Keela installed,** and not while it runs. Run `krabb service uninstall` first, or stop the `krabb-daemon` that you started yourself. Your settings, keys, and conversations stay.

## Begin With What You Have

Let Krabb write what it has now, into an empty folder, and turn that into a setup:

```bash
krabb export --path ./Krabbfile
keela export krabb
```

The `./` matters: without it, Krabb 0.1.4 says `No such file or directory`.

This writes `krabb.keela`. The `Krabbfile` has the IDs of people, so do not share it. Read the setup, change it, and move the `Krabbfile`
away, because Keela overwrites nothing that it did not write. Then:

```bash
keela check krabb.keela
keela plan krabb.keela
keela apply krabb.keela
```

They find mistakes, show what would change, and change it. With `--home`, `export`, `plan`, `apply`, and `remove` use `~/Krabbfile`.

`keela plan` also looks at your Krabb, and `keela apply` sets it up after your yes:

| Your Krabb | What Keela Does |
| --- | --- |
| Is not installed | Installs it with a [`version`](#install-krabb). Without one, it writes the file, and says so. Install Krabb, and run `keela apply` again |
| Is empty, from 0.1.4 on | Has it import the file. Krabb itself refuses when a configuration appeared meanwhile |
| Is set up, and older than 0.2 | Writes the file, and changes nothing in Krabb. Update it with `krabb update`, or [import it yourself](#import-it-yourself) |
| Is set up, from 0.2 on | Keeps a copy, has it import the file, and starts it again when it runs. When Keela did not set it up, the plan says that it takes over, and a script needs `--replace krabb` |
| Runs for the whole system | Writes the file, because only an administrator can change that Krabb. Keela uses no `sudo` |

- **One Krabb is enough on a computer.** A setup in the folder of a project also changes your usual one, for every other place as well, and the plan says so.
- **A new plugin still needs its secrets,** such as `krabb telegram setup`. Keela gives it none.
- **Even a look leaves something:** every command of Krabb can write into its `logs`.
- **Krabb gets only what the setup says.** When the `Krabbfile` has more, the plan names it, and nothing changes.
- **What you change in Krabb stays,** as [every edit](../commands.md#an-edit-outside-keela), with a name such as `--overwrite krabb:channels.telegram.owner`.
  In a Krabb older than 0.2, the plan only names it.
- **When you have another Krabb,** name its folder in a `setup`: `krabb { home = "~/krabb-shop" }`. Keela makes none by itself. It does not start that one again, because
  `krabb service restart` is for the one of the service. The same goes for `KRABB_HOME`, `KRABB_CONFIG_DIR`, and the others in your environment, which Keela follows like Krabb does.

[Programs That Take A File](../commands.md#programs-that-take-a-file) says what a plan shows. To take the file away again:

```bash
keela remove krabb.keela
```

[Commands](../commands.md) says more about each. Krabb keeps what it imported until you import something else.

## Import It Yourself

When Keela leaves your Krabb alone, these steps are yours. `keela apply` shows the commands for the check, the import, and the restart, and
`keela plan --commands` shows them again. Do the first three steps before them, and work in the folder of the `Krabbfile`.

**What the import takes away.** `--force` puts the `config` of the file in the place of the whole `config.toml`. Everything that is not in
the file goes back to what Krabb begins with:

- every rule of **Always allow**, so Krabb asks again;
- every remote client with its token and what it may do, so other agents no longer get in;
- each channel that is not in the file, with everybody whom it names. Its plugin stays installed, and then it
  [listens to strangers](#a-channel-that-the-file-does-not-name);
- everything that [an export leaves out](#what-an-export-leaves-out), such as the time zone of schedules.

Credentials, conversations, memory, and plugins that the file does not name stay. A plugin that the file names is installed again, in
exactly that version. When something fails, Krabb puts the configuration and the plugins back.

1. Make a backup. It says where it is, and `krabb backup restore` takes it back once `krabb service stop` has stopped Krabb:

   ```bash
   krabb backup create --offline
   ```

   `--offline` also copies the programs of your plugins. Without it, a plugin from a folder or from another source than the official
   index does not come back.

2. Look at what changes. Neither `krabb validate` nor `krabb import` shows it, so let Krabb write what it has now beside your file, and
   compare. Krabb also writes what it has without anybody saying it, so it is normal that lines are missing on your side:

   ```bash
   krabb export --path ./krabb-now.toml
   diff krabb-now.toml Krabbfile
   ```

   Note the `[[config.rules]]` and the `[config.clients]` in it, because you need them for step 6. Then delete `krabb-now.toml`.

3. Look whether the file is still what your setup says, and import nothing unless this ends with `Nothing to change.` and exit code 0:

   ```bash
   keela plan --check krabb.keela
   ```

   Add `--home` when you applied it with that. With any other end, the file is not what the setup says. Somebody can have changed it after
   Keela wrote it, such as an owner, an approval, or a `shell = false` that is gone, and Krabb would take that. Keela
   leaves such an edit alone, and shows none of the commands below until it is gone.

4. Check the file, and import it. Name it each time: without `--path`, Krabb 0.1.4 takes a `Krabfile` that lies beside it. `keela plan`
   warns you about one.

   ```bash
   krabb validate --path Krabbfile
   krabb import --path Krabbfile --force
   ```

   Keela shows the import without `--force`, and then Krabb refuses when it has a configuration already. With it, Krabb asks once, and
   does not ask about each plugin.

5. Give each new plugin its secrets, and restart Krabb, because an import does not reach one that runs:

   ```bash
   krabb telegram setup
   krabb service restart
   krabb doctor
   ```

   `krabb doctor` names each channel in the file that names nobody. It says nothing about one that is installed and not in the file, so
   compare the channels in `krabb plugin list` with the `[config.channels.ID]` of your `Krabbfile` yourself.

6. Set again what the import took away:

   | What | With |
   | --- | --- |
   | A command that you always allow | `krabb approval allow telegram:42 shell_run --command "cargo test"` |
   | A remote client | Its `[clients.ID]` in `config.toml`, and then `krabb client token ID` for a new token. The old one no longer works |
   | The time zone of schedules, and other settings | `krabb config set 'scheduler.timezone="Europe/Rome"'` |
   | Which plugin does what | `krabb plugin use ID --for CAPABILITY` |

   Then restart Krabb once more with `krabb service restart`, because it takes tokens and most settings only when it starts.

## An Example

```keela
agent travel {
  instructions = "Plan trips by rail."
  model = "gpt-5.5"
  krabb { provider = "openai" }
}

pub setup crab {
  targets = [krabb]
  agents = [travel]

  krabb {
    preset = "standard"
    provider = "openai"
    day_tokens = 2000000

    plugin = "openai"
    plugin_version = "0.1.0"
    plugin_source = "index:openai"
    plugin_capabilities = ["model", "vision", "context"]
  }
}

pub setup group {
  targets = [krabb]

  krabb {
    channel = "telegram"
    allow = ["-1001234567890"]
    mention = "@krabb"

    plugin = "telegram"
    plugin_version = "0.1.0"
    plugin_source = "index:telegram"
    plugin_capabilities = ["channel"]
  }
}

pub setup terminal {
  targets = [krabb]

  krabb {
    client = "tui"
    tools = "on"
    shell = "off"
  }
}
```

A setup that names people is only for you, so keep it in a file of its own and use `--home` with it:

```keela
pub setup family {
  targets = [krabb]

  krabb {
    preset = "standard"
    channel = "telegram"
    allow = ["-1001234567890"]
    owner = "123456789"
    member = ["223344556", "334455667"]
    tools = "on"
    shell = "off"
  }
}
```

One file can have many setups, and all of them make one `Krabbfile`. A setup is for all of Krabb, or for one `channel` or `client`, and it
can bring one plugin.

### Plugins

Krabb installs a plugin only when its version and its capabilities are exactly what the file says. They change with every release, so Keela
does not know them, and never guesses. `keela plan` refuses a plugin without one of them. Where to find each:

| Option | Where |
| --- | --- |
| `plugin_version` | `krabb export` writes the one that is installed, and `krabb plugin versions ID` lists all |
| `plugin_source` | `index:ID` for the official index. `index:ID@VERSION` also keeps `krabb plugin update` from replacing it. `krabb export` writes the one that is installed |
| `plugin_capabilities` | `krabb export` writes them, and `krabb plugin list` shows them |
| `plugin_revision` | Only for another source: the commit, or `local` for a folder |

A `plugin_source` that is one plain word is a plugin of the index, too. A folder beside the file begins with `./`.

## Where Everything Goes

| In Keela | In the `Krabbfile` |
| --- | --- |
| `model` and options of a setup | `[config]` |
| The same with `channel` or `client` | `[config.channels.ID]` or `[config.clients.ID]` |
| `agent` | `[config.agents.NAME]`, which is for other agents that ask Krabb |
| The options that begin with `plugin` | One of `[[plugins]]` |

- **In a project, it is `Krabbfile`, and with `--home` it is `~/Krabbfile`.** Keela never reads or changes the home of Krabb, where its keys
  and conversations are.
- **Only a `Krabbfile` is written.** Krabb 0.1.4 calls it `Krabfile`, and reads the new name with `--path`. Later versions look for a
  `Krabbfile` by themselves, and for a `Krabfile` only where there is no other. An export goes by the same rule: with both, it reads the
  `Krabbfile` and names the other one.
- **The whole file belongs to your setups**, because an import takes everything in it. When a `Krabbfile` is there with a setting or a plugin
  that your setups do not have, `keela plan` names it as in the way, and nothing is applied. When somebody adds one later, `keela plan`
  names it as drift and leaves it there. Read what it names before you import the file.
- **A setting can only be said once.** `name` and the limits count for all of Krabb, also in a setup for a channel.

### What A Project Cannot Choose

Whoever imports the file of a project gets what it says, so Keela refuses there what takes the limits away:

- `owner`, `admin`, and `member`, because the Krabb of whoever imports it would listen to them
- `approval = "auto"` and `shell = "on"`
- `loose` and `unrestricted` for every preset, and everything but `chat` for the visibility of a role
- `home` and `system` for the files of a role, and every elevation but `none`
- a plugin that is not from the official index

With `--home` you choose them for yourself, and `keela plan` shows each.

### Tools And Commands

Krabb has two sets of rules. Without any preset or role, tools and commands are off until somebody turns them on, except for tools in `tui`.
**With one, anywhere in the file, both are on wherever nobody turns them off:** in `tui` and `cli`, and for everybody whom a channel names.

- **In a project with a preset or a role, Keela writes `shell = false` for every place that it knows**, also when no setup names it: `tui`,
  `cli`, the channels of Krabb 0.1.4 (`telegram`, `discord`, `slack`, `signal`, and `whatsapp`), and each channel that a setup or its plugin
  names. A channel that a later Krabb brings is not among them. It names nobody after the import, and strangers get no tools with a preset.
  Turn `shell` off there before you name somebody.
- **With `--home`, Keela adds nothing.** Write `shell = "off"` when you want no commands.
- **`tools = "off"` or `shell = "off"` in a setup for all of Krabb** goes into each of these places, because Krabb does nothing with it above
  them. A setup for one place can still turn it on there. `"on"` for all of Krabb is refused, so say it for each place.

### Channels

- **A channel that names nobody gets no `tools` and no `shell`**, also with `--home`. Everybody who finds the channel can write to it, and
  Krabb cannot tell them apart. Name people with `owner`, `admin`, or `member`, and Krabb answers nobody else.
- **The IDs in `owner`, `admin`, and `member` are of real people**, so they only work with `--home`. An ID that is empty or has a space around
  it is refused, because Krabb gives an empty one to a message without a sender.
- **A [`channel`](../language/setups.md#channels) of a setup works too, with `--home`.** Everybody in its `people` is a member there. For an
  owner and admins, use the options.
- **Secrets have no place here.** A token goes into `krabb ID setup`, and Krabb keeps it encrypted.
- **Without any preset or role, Krabb goes by its older rules**, which do not hold the shell to a folder. Give one setup a `preset`.

#### A Channel That The File Does Not Name

Krabb takes every direct message that the plugin of such a channel hands over, whoever wrote it. What strangers get depends on the rest:

| In the file | What a stranger gets |
| --- | --- |
| No preset and no role | A chat on your account, web search of the provider, and answers with what Krabb remembers from the whole channel, also from other people |
| A `preset` | A chat on your account, without web search and tools, and only with what Krabb remembers from that chat |

So give one setup a `preset`, and remove the plugin of a channel that you do not use with `krabb plugin uninstall ID`.

Krabb explains presets and roles in [Access](https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/access.md).

## What Each Field Means

[What Each Target Has](features.md) compares the targets, field by field.

`keela check` reports what a `Krabbfile` has nothing for. Take it out, or use `optional(...)` where a setup is fine without it.

| Field | Why |
| --- | --- |
| `instructions` of a setup | Krabb keeps them in its own home, in `KRAB.md` and `KLAW.md`. Change them with `krabb hatch` |
| `description` of an agent | Krabb has only its name |
| `groups` and `mention` of a channel | Once a channel names somebody, Krabb answers nobody else, also not in a group. Its own `mention` is a word that a message needs. Use the options `allow` and `mention` |
| `token` of a channel | Krabb takes it with `krabb ID setup`, and keeps it encrypted |
| `schedules` and `memory` | Krabb keeps both in its own home |
| `mcp`, `skills`, and `hooks` | Servers are a setting of a plugin, and Krabb has no skills or hooks of a setup |
| `tools`, `allow`, `confirm`, and `deny` | Presets and roles say what Krabb can do. Use the options |

Some rules only show when the file is made, and only `keela plan` refuses what breaks one: those above, a number that is too large for Krabb,
more than 64 agents, a plugin or an agent without what it needs, and names with other than small letters, digits, and `-`. Write such a name as text, as in
`const helper = agent "code-review" { ... }`. Keela does not know which models and plugins there are. `krabb validate` finds some of
that, and the import the rest.

## Options

These go into a block `krabb { ... }` inside of the block that they are for. Each has the name that Krabb has for it, with its role or its
table in front where that is needed. `tools` and `shell` are `true` or `false` there.

| In | Option | Takes | Does |
| --- | --- | --- | --- |
| `setup` | `channel` | `String` | The channel that the setup is for, such as telegram. Its model and options then count only there |
| `setup` | `client` | `"tui"`, `"cli"` | The client that the setup is for. Its model and options then count only there |
| `setup` | `home` | `String` | The folder of another Krabb than your usual one, as KRABB_HOME has it. A whole path, or one that begins with ~/ |
| `setup` | `provider` | `String` | The plugin that models come from, such as openai |
| `setup` | `approval` | `"prompt"`, `"off"`, `"auto"` | Whether it asks before it changes something. off takes the tools away. A project cannot choose auto |
| `setup` | `preset` | `"restricted"`, `"hardened"`, `"standard"`, `"loose"`, `"unrestricted"` | What the owner can do, and the most for other roles. A project cannot choose loose or unrestricted |
| `setup` | `tools` | `"off"`, `"on"` | Whether it uses tools. on is only for a client, or a channel that names somebody |
| `setup` | `shell` | `"off"`, `"on"` | Whether it runs commands. on is only for a client or a channel with names, and not for a project |
| `setup` | `owner_preset` | `"restricted"`, `"hardened"`, `"standard"`, `"loose"`, `"unrestricted"` | What the owner can do. A project cannot choose loose or unrestricted |
| `setup` | `owner_visibility` | `"chat"`, `"integration"`, `"all"` | Which conversations the owner can reach. A project can only choose chat |
| `setup` | `owner_files` | `"folder"`, `"workspace"`, `"home"`, `"system"` | Which files commands of the owner reach. A project cannot choose home or system |
| `setup` | `owner_elevation` | `"none"`, `"packages"`, `"services"`, `"full"` | Which commands of an administrator the owner can run. A project can only choose none |
| `setup` | `owner_search` | `Bool` | Whether the provider searches the web for the owner |
| `setup` | `admin_preset` | `"restricted"`, `"hardened"`, `"standard"`, `"loose"`, `"unrestricted"` | What an admin can do. A project cannot choose loose or unrestricted |
| `setup` | `admin_visibility` | `"chat"`, `"integration"`, `"all"` | Which conversations an admin can reach. A project can only choose chat |
| `setup` | `admin_files` | `"folder"`, `"workspace"`, `"home"`, `"system"` | Which files commands of an admin reach. A project cannot choose home or system |
| `setup` | `admin_elevation` | `"none"`, `"packages"`, `"services"`, `"full"` | Which commands of an administrator an admin can run. A project can only choose none |
| `setup` | `admin_search` | `Bool` | Whether the provider searches the web for an admin |
| `setup` | `member_preset` | `"restricted"`, `"hardened"`, `"standard"`, `"loose"`, `"unrestricted"` | What a member can do. A project cannot choose loose or unrestricted |
| `setup` | `member_visibility` | `"chat"`, `"integration"`, `"all"` | Which conversations a member can reach. A project can only choose chat |
| `setup` | `member_files` | `"folder"`, `"workspace"`, `"home"`, `"system"` | Which files commands of a member reach. A project cannot choose home or system |
| `setup` | `member_elevation` | `"none"`, `"packages"`, `"services"`, `"full"` | Which commands of an administrator a member can run. A project can only choose none |
| `setup` | `member_search` | `Bool` | Whether the provider searches the web for a member |
| `setup` | `search` | `Bool` | Whether the provider searches the web there |
| `setup` | `worktree` | `Bool` | Whether each conversation has a copy of the files |
| `setup` | `allow` | `List<String>` | The IDs of the groups that it answers in |
| `setup` | `mention` | `String` | The word that a message needs, such as @krabb |
| `setup` | `owner` | `String` | The ID of the owner there. Only with --home |
| `setup` | `admin` | `List<String>` | The IDs of admins there. Only with --home |
| `setup` | `member` | `List<String>` | The IDs of members there. Only with --home |
| `setup` | `topic` | `List<String>` | The only topics that it answers in |
| `setup` | `thread` | `List<String>` | The only threads that it answers in |
| `setup` | `theme` | `Bool` | Whether it has colors |
| `setup` | `name` | `String` | What Krabb calls itself, with at most 64 letters |
| `setup` | `max_seconds` | `Int` | How many seconds a request can take, from 1 to 86400 |
| `setup` | `queue_seconds` | `Int` | How many seconds a request waits for its provider, from 1 to 300 |
| `setup` | `task_tokens` | `Int` | How many tokens a task can use |
| `setup` | `day_tokens` | `Int` | How many tokens a day can use |
| `setup` | `task_seconds` | `Int` | How many seconds models can work on a task |
| `setup` | `task_ceiling_seconds` | `Int` | To how many seconds a person can raise task_seconds |
| `setup` | `operation_seconds` | `Int` | How many seconds work outside of Krabb can take |
| `setup` | `plugin` | `String` | The ID of a plugin that the import installs. A setup has one |
| `setup` | `plugin_version` | `String` | The exact version of the plugin |
| `setup` | `plugin_source` | `String` | Where the plugin is from, such as index:telegram. A project can only choose the official index |
| `setup` | `plugin_revision` | `String` | The commit of a plugin that is not from the official index, or local for a folder |
| `setup` | `plugin_capabilities` | `List<String>` | Everything that the plugin says it can do, such as channel, exactly as it says it |
| `agent` | `provider` | `String` | The plugin that its model comes from, such as openai. Every agent needs one |

## What An Export Leaves Out

An export says each of these with its reason. Nothing of it is changed.

- **A channel or a client as a whole, when one of its limits has no place in a setup.** It could do more without that limit. The plugin of the
  channel stays behind with it. The same happens to a channel with `tools` that names nobody.
- **What has another name in the next Krabb**: `update`, `updates`, `scheduler`, `hatch`, and `shares`. A setup gets
  them once they have one name everywhere.
- Rules of **Always allow**, visibility grants, and the choice between plugins in `[config.plugins]`.
- What guests can do. Only a channel that names nobody has them, and with a setup they can chat and nothing else.
- Remote clients, because their token is only for one Krabb.
- `tools` and `shell` for all of Krabb, because Krabb goes by what each channel and client says.
- What a project cannot choose, as [above](#what-a-project-cannot-choose).
- `concurrency` and `backups`, and every setting that no version up to 0.1.4 knows. What can run, holds something back, or
  shares something comes first. Of all others, a file with more than 100 only gets their number.

It says nothing about what `krabb export` leaves out, too: instructions, schedules, memory, servers, the settings of plugins, and every secret.

## Sources

Everything here is from the documentation of Krabb 0.1.4:
[the file](https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/krabfile.md),
[configuration](https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/configuration.md),
[access](https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/access.md), and
[commands](https://github.com/krabblab/krabb/blob/v0.1.4/krabb-docs/commands.md). What an import replaces, what `krabb validate` and `krabb import`
show, and how long a name can be are from [its source](https://github.com/krabblab/krabb/tree/v0.1.4/krabb-runtime/src).
