---
name: reviewer
description: Reviews a change before it is merged
display_name: Reviewer
tools:
  - read_file
  - read_many_files
  - list_directory
  - grep_search
  - glob
  - mcp_docs_*
model: gemini-2.5-pro
max_turns: 20
temperature: 0.2
---

Look for mistakes first, and for style last.
