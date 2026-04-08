---
name: memoir
description: Use this project as a local markdown memory manager backed only by `.memoir/**/*.md`. Trigger when asked to add, list, search, update, remove, or validate small local memories through the memoir CLI.
---

# Memoir Skill

Use this skill when the task is to store or retrieve small local memories in this repository's `memoir` system.

## When To Use

- Persist short project knowledge as Markdown memories
- Search existing local notes for an agent
- Update a memory's frontmatter or body
- Delete a memory by `id`
- Validate the entire `.memoir` tree with `check`

Do not use this skill for:

- vector search
- remote sync
- large document corpora
- semantic retrieval design

## Current Contract

- Storage root is `./.memoir` by default
- `--root` points to the `.memoir` directory itself
- The only source of truth is `.memoir/**/*.md`
- Supported frontmatter fields are `title`, `date`, `summary`
- `category` is the directory path, not a frontmatter field
- `search` only matches the body, case-insensitive, with OR semantics across keywords

## Preferred Workflow

1. Run `memoir search --keywords ...` to discover relevant paths.
2. Read the returned `.memoir/.../*.md` path directly.
3. If editing by hand, run `memoir check` afterward.
4. Use `memoir add` for new memories and `memoir update` for controlled edits.

## Useful Commands

Create a memory:

```bash
memoir add \
  --filepath ./note.md \
  --title "Borrow checker notes" \
  --date "2026-04-08 21:00:00" \
  --category rust/core
```

Search and inspect paths:

```bash
memoir search --keywords borrow checker --limit 5
memoir list --category rust --sort-by date
```

Update or remove:

```bash
memoir update --id 8a174fba --summary "revised summary"
memoir remove --id 8a174fba
```

Validate:

```bash
memoir check
```

## If You Need To Change Code

Read `AGENTS.md` first. Keep the project inside its current boundary:

- file-backed
- local-only
- strict frontmatter validation
- agent-friendly path output
- no SQLite
- no embeddings
