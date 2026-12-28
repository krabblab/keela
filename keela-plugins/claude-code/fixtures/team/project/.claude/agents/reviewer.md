---
name: reviewer
description: "Reviews a change: use it before every commit"
tools: Read, Glob, Grep, Bash, mcp__tickets__*
disallowedTools: Write
model: opus
permissionMode: plan
maxTurns: 30
skills:
  - release-notes
mcpServers:
  - tickets
  - browser:
      type: stdio
      command: browser-server
hooks:
  PreToolUse:
    - matcher: "Bash"
      hooks:
        - type: command
          command: "./only-reads.sh"
memory: project
color: purple
---

Look for mistakes first, and for style last.

---

Say where each mistake is.
