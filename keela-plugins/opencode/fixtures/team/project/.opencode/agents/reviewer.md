---
description: Reviews a change before it is merged
mode: subagent
steps: 30
permissions:
  - action: "*"
    resource: "*"
    effect: deny
  - action: read
    resource: "*"
    effect: allow
  - action: glob
    resource: "*"
    effect: allow
  - action: grep
    resource: "*"
    effect: allow
  - action: skill
    resource: release-notes
    effect: allow
  - action: docs_*
    resource: "*"
    effect: allow
  - action: read
    resource: "*.env"
    effect: ask
  - action: read
    resource: "*.env.*"
    effect: ask
  - action: read
    resource: "*.env.example"
    effect: allow
  - action: read
    resource: "*"
    effect: ask
  - action: glob
    resource: "*"
    effect: ask
  - action: grep
    resource: "*"
    effect: ask
  - action: skill
    resource: release-notes
    effect: ask
  - action: docs_*
    resource: "*"
    effect: ask
  - action: glob
    resource: "*"
    effect: allow
  - action: read
    resource: "*"
    effect: allow
  - action: read
    resource: .env
    effect: deny
  - action: read
    resource: .env/*
    effect: deny
  - action: read
    resource: "*/.env"
    effect: deny
  - action: read
    resource: "*/.env/*"
    effect: deny
---

Look for mistakes first, and for style last.
