# AGENTS.md

This file guides agents contributing code or documentation to `memoir`.

## Purpose

`memoir` is a local, lightweight, non-vector memory manager for small Markdown documents. It is designed for short notes, project conventions, technical reminders, and other compact knowledge fragments that benefit from deterministic local storage and retrieval.

Project priorities:

- local-first
- file-first
- small-memory-first
- Markdown as the human-facing source format
- deterministic CLI behavior
- strict parsing over permissive silent repair
- non-embedding retrieval

## Core Boundary

Do not casually expand this project into:

- a vector database
- a remote sync service
- a multi-user web product
- a large-scale document platform
- a general semantic search framework
- a dual-state database plus file mirror

The intended operating range is:

- one local `.memoir/` tree
- short Markdown memories
- small to moderate corpus sizes
- agent-facing CLI workflows

## Storage Contract

The storage contract is now file-backed and singular:

- one `.memoir/` directory
- one Markdown file per memory
- `.memoir/**/*.md` is the only source of truth

There is no SQLite layer anymore. Do not reintroduce one unless the project scope is intentionally changed.

## Product Shape

The product has two public faces:

1. CLI for humans and agents
2. Rust library modules that back the CLI

Current command set:

- `init`
- `add`
- `remove`
- `list`
- `update`
- `search`
- `check`

Removed commands should stay removed unless there is a strong reason:

- `show`
- `import`
- `tags`
- `stats`

## Architecture

Current module split:

- `src/cli.rs`
  - CLI parsing
  - command dispatch
  - output formatting
- `src/service.rs`
  - filesystem-backed orchestration
  - add/list/update/remove/search/check flows
  - path handling
  - sorting and keyword scoring
- `src/frontmatter.rs`
  - strict frontmatter parsing
  - Markdown rendering
  - summary generation
  - date validation
- `src/model.rs`
  - request/response/domain structs
  - check issue/report structs
- `src/error.rs`
  - project error types

High-level flow:

1. CLI resolves the memoir root
2. `MemoirService` reads or writes `.memoir/**/*.md`
3. `frontmatter` validates file structure
4. CLI renders agent-friendly output with `id`, `title`, `path`, `summary`, `date`

## Parsing Rules

Frontmatter is intentionally strict.

Supported fields:

- `title`
- `date`
- `summary`

Behavioral expectations:

- unsupported fields should fail
- malformed YAML should fail
- non-string mapping keys should fail
- bad field types should fail
- empty content should fail
- missing frontmatter should fail
- invalid UTF-8 should fail

`category` is not a frontmatter field. It is derived from the file path under `.memoir/`.

## Category Rules

Category is the directory path below `.memoir/` and above the file name.

Each path segment must:

- contain only `a-z`, `0-9`, `-`
- not be empty
- not be `.` or `..`

Examples:

- valid: `security`
- valid: `security/binary`
- invalid: `security//binary`
- invalid: `security/../binary`
- invalid: `安全/二进制`

## Search Rules

Search behavior is intentionally simple:

- search only the body
- keywords are ORed
- matching is case-insensitive
- output remains stable and agent-readable

Do not add embeddings, semantic ranking layers, or heavyweight indexing without explicitly changing project scope.

## CLI Rules

CLI output is part of the product contract.

Keep it:

- readable by humans
- easy for agents to parse heuristically
- stable across minor refactors

Be cautious when changing:

- search result layout
- list result layout
- `check` error format
- `id` display format
- printed `path` semantics

## Contribution Expectations

When making a change:

1. preserve the local, lightweight, file-backed scope
2. prefer extending existing modules over adding unnecessary layers
3. keep parsing, service logic, and CLI formatting separated
4. add tests for both happy path and malformed inputs
5. add long-sequence tests when changing CRUD flows

## Testing Standard

This repo values aggressive test coverage.

New changes should usually add or update tests in one or more of these categories:

- parser validation tests
- service-layer behavior tests
- check/reporting tests
- long-sequence state transition tests
- CLI integration tests

Particularly important:

- malformed frontmatter
- invalid UTF-8 files
- invalid category paths
- duplicate IDs
- update/move consistency
- repeated add/update/remove/search sequences

Baseline command:

```bash
cargo test
```

If a change affects parsing or state transitions, do not stop at a single happy-path test.

## Documentation Expectations

Keep the three root docs distinct:

- `README.md`
  - human usage
- `SKILL.md`
  - agent usage
- `AGENTS.md`
  - contributor guidance

Do not duplicate large paragraphs across all three files. Each file should optimize for its own audience.

## Safe Defaults

Prefer these defaults unless a task clearly requires otherwise:

- stay local
- stay strict
- stay simple
- keep memories small
- keep retrieval lightweight
- keep path output stable

## Current Gaps

These are known and acceptable for now:

- body search is a simple file scan, not a persistent index
- `check` reports errors but does not autofix them
- `date` is maintained by the caller or agent, not auto-rewritten on manual edits

If you work on any of these, preserve current behavior and extend tests before broadening scope.
