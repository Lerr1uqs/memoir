---
name: memoir
description: Use this project as a local markdown memory manager for small, non-vector memories. Trigger when asked to store, search, list, update, delete, or import local notes through the memoir CLI or its Rust service layer.
---

# Memoir Skill

Use this skill when the task is to store or retrieve small local memories in this repository's `memoir` system.

## When To Use

- Persist short project knowledge as Markdown memories
- Search existing local notes for an agent
- Import a directory of Markdown files
- Update or delete existing memories
- Inspect tags or storage stats

Do not use this skill for:

- vector search
- remote knowledge sync
- large document corpora
- long-form semantic retrieval design

## Preferred Workflow

1. Use `MEMOIR_ROOT=/path ...` or `--root /path` to avoid writing into an unexpected store.
2. If the binary is not installed, run via `cargo run -- ...` from repo root.
3. Prepare UTF-8 Markdown input files.
4. Use `memoir add` for one file and `memoir import` for many files.
5. Use `memoir search` first, then `memoir show <id>` for the full entry.
6. Use `memoir update` instead of manual DB edits.
7. Use `memoir delete` to remove both DB state and rendered doc copies.

## Input Rules

- Supported frontmatter fields: `title`, `summary`, `source`, `date`, `tag`, `tags`
- `tag` and `tags` cannot coexist
- Unsupported frontmatter fields are rejected
- Empty content is rejected
- Invalid UTF-8 files fail fast
- Query terms are split on whitespace

## Useful Commands

Single add:

```bash
memoir add --title "Thread 约定" --tags thread --content ./note.md
```

Search and inspect:

```bash
memoir search "thread message" --tags thread --limit 5
memoir show 5fb13029
```

Update and clear tags:

```bash
memoir update 5fb13029 --content ./revised.md --tags revised
memoir update 5fb13029 --clear-tags
```

Batch import:

```bash
memoir import ./notes --pattern "**/*.md" --tags imported
```

## Implementation Notes

- Current default retriever: `SQLite FTS5`
- `TF-IWF` retriever is only a placeholder and is not implemented
- Storage is local SQLite plus rendered Markdown copies under `docs/`

## If You Need To Change Code

Read `AGENTS.md` first. Keep changes inside the current project boundary:

- small local memories
- strict parsing
- agent-friendly CLI output
- non-embedding retrieval
