# Install Keela

> There is no release yet. Until the first one, [build Keela](../README.md#development).

## Linux And macOS

```bash
curl -fsSL https://github.com/krabblab/keela/releases/latest/download/install.sh | sh
```

It puts `keela`, its runtime, and a folder with its [plugins](plugins.md#install-a-plugin) into `~/.local/bin`, and says what to do when your shell does not look
there. Linux needs glibc 2.28 or newer, as in Debian 10 and RHEL 8.

## Windows

```powershell
irm https://github.com/krabblab/keela/releases/latest/download/install.ps1 | iex
```

It puts them into `%LOCALAPPDATA%\Programs\Keela\bin`, and adds that folder to your `PATH`. The programs have no
signature of a publisher yet, so Windows can ask before it runs them, and Smart App Control blocks them.

## Add Your Agents

Keela comes with a plugin for each agent that it sets up, and uses none before you trust it:

```bash
keela target list
keela target add codex
```

[What Each Target Has](targets/features.md) compares them. After an update of Keela, `keela target list` says which of yours have
another version.

## Choices

Both installers read these from the environment. Running one again replaces Keela with the version it
installs.

| Variable | Meaning |
| --- | --- |
| `KEELA_VERSION` | Another version, such as `0.1.0` |
| `KEELA_PREFIX` | Another place, which gets a folder `bin` |
| `KEELA_RELEASE_BASE` | Another address of the release files, with `https://` or `file://` |
| `KEELA_KEEP_PATH` | On Windows, `1` leaves your `PATH` as it is |

With `curl ... | sh`, a variable goes before `sh`, which is what reads it:

```bash
curl -fsSL https://github.com/krabblab/keela/releases/latest/download/install.sh | KEELA_VERSION=0.1.0 sh
```

## Check A Download

The installers compare what they download with `SHA256SUMS` from the same release, and install nothing
when it differs. To do it yourself, download the archive and `SHA256SUMS` into one folder:

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

GitHub also signs which workflow and commit built each file. This needs the
[GitHub CLI](https://cli.github.com):

```bash
gh attestation verify keela-v0.1.0-linux-x86_64.tar.gz --repo krabblab/keela
```

## Build For Other Systems

`keela build --system` needs the runtime of that system. Each release has them as single files, such as
`keela-runtime-windows-x86_64.exe`. Download one from the version of Keela that you have, check it as
above, and put it beside `keela` under the same name.

## Remove Keela

Delete `keela`, every `keela-runtime`, and the folder `keela-plugins` from the folder they are in. Besides,
Keela keeps a [cache](commands.md#cache), and in the folder above [your plugins](plugins.md#install-a-plugin) what it knows of
each setup. Take your setups away with `keela remove` first, because afterwards nothing knows what they wrote.
