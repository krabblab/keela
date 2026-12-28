# Copywriting

How Keela speaks: on the command line, in errors, and in the handbook. Follow these rules for
any text a person reads, whether a person or an agent writes it. [PRODUCT.md](PRODUCT.md) says
what Keela stands for, and [DESIGN.md](DESIGN.md) how it looks.

## Table Of Contents

- [Voice](#voice)
- [Words](#words)
- [Messages](#messages)
- [Mistakes](#mistakes)
- [Terminal Text](#terminal-text)
- [Docs](#docs)
- [Project Text](#project-text)

## Voice

- **Plain.** Write for somebody who sets up an agent for the first time. Use short, common
  words, and no hype, jokes, em dashes, middle dots, or emoji.
- **Short.** One idea in each sentence, and the fewest words that stay clear.
- **Honest.** Say what happened, what did not, and what Keela could not find out.
- **To the reader.** Address the reader as "you", and call Keela "Keela", never "we" or "I".
- **Never to blame.** "There is no file main.keela." is fine, and "You gave a wrong file." is
  not.

Everything in the repository is in English: code, messages, tests, fixtures, and docs.

## Words

Use one word for each thing, and the same word everywhere.

| Say | For | Not |
| --- | --- | --- |
| setup | What a person declares and gives to agents | config, stack, module |
| agent | A program that works with a model, and what a setup calls by that name | assistant, bot |
| target | The agent that a setup is for, where the name in the source is meant | provider, platform |
| plugin | The program that knows one target | extension, adapter |
| plan, apply, remove | The three steps, always with these words | preview, deploy, destroy |
| add, change, remove | What a plan does to a file or an entry | create, update, delete |
| drift | What somebody changed since Keela wrote it | conflict, override |
| in the way | What a person has to settle before a plan can be applied | blocked, error |
| leave out | What a setup or an export goes without, always named | skip, ignore |
| secret | A value that never stands in a source | credential, variable |

In a title or a sentence for people, use the name of an agent, such as Claude Code. Use
`claude_code` where somebody has to type it.

## Messages

- **Lead with the outcome.** "Nothing was changed, because you did not agree."
- **Say each thing once.** What stands right above a question is not repeated below it, and a
  "no" is answered with one sentence.
- **End with one next step**, as a command that can be copied, when there is one.
- **An empty list** says that there is nothing and how to add something.
- **Numbers have a unit**, and paths are the real ones.
- **A question can be answered with yes or no**, and says what a yes allows. Everything but a
  clear yes is a no.
- **A secret never shows**, not even a part of it.

## Mistakes

A mistake has four parts, always in this order:

1. The place, what is wrong, and the code.
2. The line of the source, with a mark below the part that is meant.
3. What helps, as something to write or to run.
4. Once at the end, how many there are and the page about the first one.

```text
team.keela:20:3: this setup has no field `servers` [K304]
  20 |   servers = [
     |   ^^^^^^^
Write `mcp`. The servers that give it more tools.

1 mistake. Read about K304 on https://github.com/krabblab/keela/blob/main/keela-handbook/errors.md#k304
```

What went wrong without a place in the source is one sentence with what to do about it. It begins
with a capital letter, except for a name such as `main.keela`.

## Terminal Text

- **Groups.** Lines that belong together form a group, with one blank line between two groups and
  none inside of one. A tree has its own blank lines.
- **Titles.** Begin a group with `▌ ` and a short title in Title Case, and leave no blank line
  after it. A group of one or two sentences needs none.
- **Trees.** Show what there is more than one of as a tree, never as columns. What belongs to
  something stands below it. After a branch with details comes a blank line, and branches
  without any stay together. A leaf has no period at its end, unless it is
  more than one sentence.
- **Order.** Begin with what was asked for. Warnings, numbers, and the next step come after it, so
  the end of the output says where somebody stands.
- **Marks.** `+ add`, `~ change`, `- remove`, and `! drift`: always the mark and the word. `✓` is
  for what is done, `✗` for what is not met, and `›` for where somebody types.
- **Sentences.** Put each one on its own line, or join two short ones with "and", "so", or
  "because". No semicolons.
- **Questions.** Leave a blank line above and below, and put the answer on a line of its own.
- **No color needed.** Everything reads the same in a pipe, and with `NO_COLOR`.

```text
▌ Codex
├─ + add .codex/agents/reviewer.toml
└─ .codex/config.toml
   ├─ + add one item of `hooks.PostToolUse`
   └─ + add `mcp_servers.docs`

3 to add, 0 to change, 0 to remove in /home/ada/shop.

Make these changes? [y/N]
› y

✓ Gave the setup `dev` to Codex, with 3 added.
```

What tools read, such as `--json` and exit codes, follows
[Commands](keela-handbook/commands.md#json) and changes only on purpose.

## Docs

- Begin a page with what it covers, in one sentence.
- Use tables for facts with the same parts, numbered lists for steps, and short paragraphs for the
  rest.
- Show real output, copied from a run.
- Describe what is there. Plans belong in [ROADMAP.md](ROADMAP.md).
- Explain a thing in one place, and link to it.

## Project Text

- Headings, issues, and names of groups are in Title Case.
- Commits are lowercase Conventional Commits, as [CONTRIBUTING.md](CONTRIBUTING.md#commit-messages)
  says.
- A line in the changelog says what somebody can do now, and begins with a verb.
