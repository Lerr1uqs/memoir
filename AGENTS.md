# AGENTS.md

This file guides agents contributing code or documentation to `memoir`.

## Purpose

`memoir` is a local, lightweight, non-vector memory manager for small Markdown documents. It is designed for short notes, project conventions, technical reminders, and other compact knowledge fragments that need deterministic local storage and retrieval.

Project priorities:

- local-first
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

The intended operating range is:

- local SQLite
- short Markdown memories
- small to moderate corpus sizes
- agent-facing CLI workflows

If a change pushes the project outside that boundary, call it out explicitly before implementing it.

## Product Shape

The product has two public faces:

1. CLI for humans and agents
2. Rust library modules that back the CLI

The storage contract is local and simple:

- one SQLite database
- one rendered Markdown copy per memory under `docs/`

## Architecture

Current module split:

- `src/cli.rs`
  - CLI parsing and output formatting
  - command dispatch
- `src/service.rs`
  - application orchestration
  - add/search/update/delete/import flows
  - writes rendered Markdown copies
- `src/storage.rs`
  - SQLite schema and queries
  - memory persistence, tag persistence, FTS table maintenance
- `src/frontmatter.rs`
  - Markdown parsing
  - YAML frontmatter validation
  - title, summary, date, tag normalization
- `src/retriever.rs`
  - retrieval abstraction
  - `Retriever` trait
  - current `SqliteFtsRetriever`
  - placeholder `TfIwfRetriever`
- `src/model.rs`
  - request/response/domain structs
- `src/error.rs`
  - project error types

High-level flow:

1. CLI parses user input
2. `MemoirService` coordinates file parsing and repository operations
3. `Repository` persists rows and keeps FTS state in sync
4. `Retriever` implementation performs the actual search
5. CLI renders structured output for humans and agents

## Retrieval Rules

Retrieval must remain pluggable.

Current rule set:

- all retrieval logic goes behind `Retriever`
- `MemoirService` should depend on the trait, not on a concrete search engine
- SQLite FTS is the current default
- new retrievers must preserve observable CLI behavior where practical

If implementing `TfIwfRetriever` or a future retriever:

- keep the trait contract stable unless there is a strong reason
- add dedicated retriever tests
- ensure tag filtering semantics stay aligned
- do not introduce embeddings or vector dependencies unless the project scope is intentionally changed

## Parsing Rules

Frontmatter is intentionally strict.

Supported fields:

- `title`
- `summary`
- `source`
- `date`
- `tag`
- `tags`

Behavioral expectations:

- unsupported fields should fail
- malformed YAML should fail
- non-string mapping keys should fail
- bad field types should fail
- empty content should fail
- `tag` and `tags` together should fail

Do not silently accept bad input just to be forgiving. The project is supposed to be reliable for downstream agents.

## CLI Rules

CLI output is part of the product contract.

Keep it:

- readable by humans
- easy for agents to parse heuristically
- stable across minor refactors

Be cautious when changing:

- search result layout
- list layout
- `show` output format
- error phrasing that tests rely on
- short-ID behavior

## Contribution Expectations

When making a change:

1. preserve the local, lightweight, non-vector scope
2. prefer extending existing modules over adding unnecessary layers
3. keep parsing, storage, service, and CLI responsibilities separated
4. add tests for both happy path and malformed inputs
5. add sequence tests for stateful behavior when changing CRUD or import flows

## Testing Standard

This repo values aggressive test coverage.

New changes should usually add or update tests in one or more of these categories:

- parser validation tests
- repository persistence tests
- service-layer behavior tests
- long-sequence state transition tests
- CLI integration tests

Particularly important:

- malformed frontmatter
- unsupported fields
- non-UTF-8 files
- ambiguous ID prefixes
- import success/failure mixtures
- update/delete/index consistency
- repeated add/search/update/delete sequences

Current baseline command:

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
- keep CLI text stable

## Current Gaps

These are known and acceptable for now:

- `TfIwfRetriever` exists only as a placeholder
- there is no dedicated fuzz harness yet
- Chinese tokenization is not yet implemented beyond SQLite unicode tokenization

If you work on any of these, preserve current behavior and extend tests before broadening scope.
