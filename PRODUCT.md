# Product

What Keela stands for. When two ways are possible, take the one that fits these principles.
[ROADMAP.md](ROADMAP.md) holds the contracts and the plan, [COPYWRITING.md](COPYWRITING.md) how
Keela speaks, and [DESIGN.md](DESIGN.md) how it looks.

## Table Of Contents

- [What It Is](#what-it-is)
- [Principles](#principles)
- [What It Is Not](#what-it-is-not)

## What It Is

Keela is the language to declare, install and ship AI agents. A file says which agents somebody
has, what they know, what they can use, and what they may do. Keela brings a computer to that
state, and shows every change before it makes one.

## Principles

### One Contract For Every Agent

Instructions, skills, servers, hooks, permissions, and models mean the same for each agent. A
plugin translates them, and the source does not change. Going from one agent to another should
take one word:

```keela
targets = [codex]
```

Infrastructure tools have one language and another vocabulary for each cloud. Keela has one
vocabulary, so what somebody learned and wrote stays theirs when they switch.

- Put a field in the contract as soon as several agents have the same thing, whatever they call it.
- Keep what only one agent has in the block of that agent.
- Judge a change by a switch: does it make going from one agent to another harder?

### Nothing Goes Quietly

An agent can lack something that a setup has. Then its plugin does not have that field, and Keela
says so. It never pretends that something works, and a limit of the contract is never dropped: an
agent that cannot be held to it does not get the setup.

### Show, Ask, Then Do

A plan shows everything, one yes is for all of it, and what is done is what was shown. What can
run commands gets a question of its own, and so does what comes from the internet. In a script, a
flag says yes to each of them.

### What Is Yours Stays Yours

Keela changes and removes only what it wrote. An edit by hand is shown and stays until somebody
decides. The files are the ordinary files of each agent, and go on working without Keela.

### Anybody Can Read It

People who never wrote a program change a setup, too, and so do agents. So the language is small,
each mistake says how to fix it, and the output reads at a glance.

### Private From The Start

Keela has no telemetry and asks only the addresses that a setup or a plugin names. A secret stays
where it is kept, and only its name is in a source.

## What It Is Not

- **No agent.** It never tells one what to do, sends no prompt, and has no loop with a model.
- **No tool for clouds.** It sets up agents and what they need.
- **No marketplace of its own code.** The core knows no vendor, and every agent is a plugin that
  only the user installs.
