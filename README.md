# Fanger Academy

A terminal-native, local-first personal learning university built with Rust and Ratatui.

## Run

```bash
cargo run
```

## Keyboard shortcuts

- `Ctrl+K` / `Ctrl+P` — command palette
- `Ctrl+F` — search the catalog (`Tutor` searches conversations)
- `Ctrl+L` — resume the most recent unfinished lesson
- `T` / `Ctrl+T` — AI Assistant
- `W` — What to Learn? (create and review a course plan with the active AI provider)
- `D`, `A`, `C`, `F`, `S`, `G` — Dashboard, Academies, Learning, Search, Statistics, Settings
- `?` — keyboard shortcuts
- `Esc` — close an overlay, stop generation, or return to Dashboard
- `Q` / `Ctrl+C` — quit
- `P` — AI & Models (from the AI Assistant use `Alt+P`)
- `H` / `?` — Help Center
- `Alt+N`, `Alt+R`, `Alt+X`, `Alt+C` — new, rename, delete, or clear a conversation

## Phase 1.5 features

- Mouse and keyboard navigation
- Searchable Help Center
- AI provider configuration persistence
- OpenAI-compatible local and remote provider testing
- Linux system-keyring API-key storage when available
- Expanded command palette

## Phase 1.6 features

- Multi-field provider configuration modal
- Real OpenAI-compatible `/chat/completions` requests
- SSE delta parsing and non-streaming response parsing
- Persistent conversation metadata and messages
- Tutor status, stop request, quick actions, and provider/model display
- Separate model discovery and chat-completion tests

## Phase 1.7 features

- Incremental SSE parser for chunk boundaries and `[DONE]`
- Real async HTTP byte streaming to the Tutor UI
- Multi-line Shift+Enter input, paste, input history, and bracketed paste
- Copy, retry, delete, and quick explanation/summarize actions
- Real rename and confirmed-delete conversation dialogs
- Conversation search and persisted timestamps/provider/model metadata
- Structured settings center with persistent TOML settings
- Custom provider headers and provider test history/latency fields

## Persistence audit (Phase 1.7)

Current persistence is file-based, not SQLite:

- Provider configuration: `providers.toml`
- User settings: `settings.toml`
- Conversations and messages: `conversations.json`
- API keys: Linux system keyring (never copied into the configuration files)

Before a future SQLite migration, preserve these files and import them in one
transaction into versioned tables. Keep the originals as backups until imported
row counts and conversation/message content have been verified. Store keyring
references, not API-key values, in the database.

## Phase 2.1 SQLite foundation

The application initializes its learning database at
`<platform local data directory>/fanger-academy/academy.db` (on Linux,
`~/.local/share/fanger-academy/academy.db`). It uses bundled SQLite, enables
foreign keys, WAL journaling, and a five-second busy timeout. On Unix, the
application data directory is set to mode `0700` and the database file to
`0600`. The private directory also prevents other users from accessing SQLite
WAL/SHM sidecars, but their individual file modes are not explicitly verified.

Schema version 1 provides academies, courses, modules, chapters, lessons,
learning progress, notes, assessment attempts, and review items. Foreign keys
cascade through the curriculum hierarchy; repository inputs and SQL CHECK
constraints validate identifiers, ordering, difficulty, progress scores,
timestamps, and JSON fields. UTC timestamps are stored as RFC 3339 text. Schema
changes are applied transactionally and recorded in SQLite `user_version`;
opening a database from a newer unsupported schema version fails without
running migrations.

The database is initialized once in `main` and moved into `App`; the owned
connection remains alive for the entire TUI lifetime. Application code accesses
typed repositories through `App::database().repositories()`. Repository
implementations accept the same connection backing both normal access and
transaction-scoped access, avoiding duplicate SQL code. Use
`Database::transaction(|repositories| { ... })` for multi-step operations;
returning an error rolls back all repository writes, and successful closure
completion commits them.

The existing provider, settings, and conversation interfaces still use their
original stores:

- Configuration files remain under the platform configuration directory:
  `settings.toml`, `providers.toml`, and `conversations.json`.
- API keys remain in the system keyring and are never read into or written from
  SQLite.
- No legacy file is imported, moved, or overwritten by initialization. A
  future import should be an explicit, backed-up, idempotent transaction, with
  source files retained until record counts and representative content are
  verified. Conversation/provider migration should be separately scoped.
- Back up `academy.db` while the application is closed, or use SQLite's backup
  API for a consistent online backup; copying only the main file while WAL is
  active may omit recent data.

## Phase 2.3 Persistent academic catalog

The Academies screen reads its catalog exclusively through SQLite repositories.
It supports navigation from academies through courses, modules, chapters, and
lesson metadata, plus create and edit workflows at each level.
Use `N` to add an item, `U` to update the selected item, `Enter` to open it,
`Esc` to return, and `Ctrl+F` to search the current level. Academy deletion
requires explicit `Y` confirmation; academies containing learning progress,
notes, assessment attempts, or review records are protected from deletion.

An empty catalog is not seeded automatically. Start with `N` on the Academies
screen to create content manually, or press `W` to ask the active AI provider
for a progressive course outline. Select the language (Persian is the default;
English is also supported) and difficulty, review the complete outline, then
press `A`/`Enter` to save it transactionally. `R` regenerates without creating
catalog duplicates; `D` or `Esc` discards the preview.

Generated plans provide course structure and lesson briefs, not complete
authored textbooks. In a lesson, press `G` to generate structured educational
content. It is saved separately as a draft; select a draft section and press
`Enter` to accept it, `X` to request deletion, or `Shift+R` to regenerate the
unapproved draft. Accepted sections are never replaced by generation. Press
`T` to discuss the current lesson with the AI Assistant. The tutor receives
targeted course, lesson, section, progress, assessment-attempt, and review
context; unrelated personal notes are not sent. It can guide coding attempts
and quiz vocabulary, but it does not execute code or provide an isolated lab
environment. Security-related lessons are constrained to defensive and
authorized learning.

The backward-compatible schema-v3 migration adds separate lesson-section
draft storage while preserving existing accepted content and records. Schema
v2 includes bookmarks, assessments and submissions, review history, learning
activity, and full-text catalog search. The reader, progress/resume flow,
notes, bookmarks, reviews, assessment attempts, search, and persisted
dashboard summaries use typed repositories. Labs are not implemented and do
not execute code or commands.

Run the isolated database and application tests with:

```bash
cargo test
```

Run database and application tests with:

```bash
cargo test
```

## Optional Python coding assistant

This repository also contains an independent Python 3.11+ terminal coding
assistant named `fanger`. It does not replace or migrate the Rust learning
application; its sessions and configuration are stored separately. Without an
API key it uses deterministic offline demo responses and does not change files.

Install on Linux or in Termux:

```sh
pkg update
pkg install python git
python -m venv .venv
. .venv/bin/activate
pip install -r requirements.txt
python -m fanger
```

In Termux, install Termux:Style and choose a font with Persian glyphs for the
best Persian display. Text rendering and bidirectional shaping depend on the
terminal font and optional shaping packages. Configure an OpenAI-compatible
endpoint in `~/.config/fanger/config.toml` and set the environment variable
named by `provider.api_key_env` to leave demo mode. Project-local shell input
(`! command`) requires an explicit one-time approval and is disabled in Plan
mode. File operations are confined to the opened project root.

Current scope: the connected provider streams chat responses, while project
inspection is available through the file tree and explicit `@path` references.
The model-driven function/tool-call loop and approval flow for AI-proposed edits
are not wired yet; Build mode does not silently let the model modify files.
The file editor is opt-in and its accepted saves can be undone. Slash commands
are submitted with Enter (there is not yet a live slash autocomplete), and the
theme command cycles or selects a named theme rather than previewing themes in
a live palette.

Useful Python assistant shortcuts: `Ctrl+P` opens commands, `Ctrl+N` starts a
session, `Ctrl+B` toggles context, `Ctrl+T` toggles the file tree, `Tab` toggles
Build/Plan, `Ctrl+J` inserts a newline, and `Esc` cancels generation. Slash
commands include `/new`, `/sessions`, `/models`, `/theme`, `/lang`, `/mode`,
`/undo`, `/share`, `/init`, `/help`, and `/exit`.

Run Python tests with:

```sh
python -m pytest
```
# fanger-learning-local
