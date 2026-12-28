---
name: release-notes
description: Writes the notes for a release. Use it when somebody asks what is new.
argument-hint: [version] [format]
allowed-tools: Bash(git log *) Read
disable-model-invocation: true
metadata:
  owner: shop
---

# Release Notes

Use `scripts/changes.sh`, and the example in [example.md](example.md).

The last release was !`git describe --tags --abbrev=0`.
