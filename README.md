# Fanger Academy

A terminal-native, local-first personal learning university built with Rust and Ratatui.

## Run

```bash
cargo run
```

## Keyboard shortcuts

- `Ctrl+K` / `Ctrl+P` — command palette; `Tab`/`BackTab` moves the highlighted menu item and arrows move through lists
- `Ctrl+F` — search the catalog (`Tutor` searches conversations)
- `Ctrl+L` — resume the most recent unfinished lesson
- `T` / `Ctrl+T` — AI Assistant
- `W` — What to Learn? (create and review a course plan with the active AI provider)
- `D`, `A`, `C`, `F`, `S`, `G` — Dashboard, Academies, Learning, Search, Statistics, Settings
- `?` — keyboard shortcuts
- `Esc` — close an overlay, stop generation, or return to Dashboard
- `Q` / `Ctrl+C` — quit
- `P` — FANGER AI HUB (from the AI Assistant use `Alt+P`)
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

## FANGER AI HUB

Open the Hub with `P` or from Settings → AI & Models. It opens **My Providers**;
press `M` to browse the built-in provider marketplace. Search with `/`, cycle
the All/Free/Paid/Trial/Local filters with `F`, move with the arrow keys, and
press `Enter` for setup details. `W`, `R`, `K`, and `D` open the catalog's
official website, registration page, API-key page, or documentation when a
verified link is available. `A` starts connecting a supported provider using
the existing account editor.

The catalog is descriptive metadata, not a live availability or quota feed.
Free/trial access can change; check the provider's current terms and model
pricing. Providers whose protocol is not supported by the current runtime are
listed but cannot be connected from the marketplace yet. Smart routing,
interactive fallback selection, cross-provider automatic switching, token/cost
analytics, quota reporting, and protocol adapters beyond OpenAI-compatible
Chat Completions are not implemented in this milestone.

## AI provider profiles

The Rust app supports multiple named OpenAI-compatible provider profiles. On
the Hub's **My Providers** view, press `A` to add or `E` to edit a profile; enter
a display name and API base URL. Remote accounts require HTTPS and reject
localhost/private IP endpoints; local profiles accept localhost/private-network
hosts while link-local metadata addresses are blocked. Redirects are disabled
for API requests.
Press `Ctrl+M` in the editor to request `/models`; select a returned model with
the arrow keys and Enter, or type a model ID manually for providers that do
not expose model discovery. Saving stores each profile and its discovered
model list, so endpoint, key and model remain associated with that profile.
API keys are stored in the OS keyring, not in `providers.toml`. Re-enter a key
to replace it; leave the masked field blank to keep the stored key. Use `D` on
the provider list to activate a profile and switch between saved configurations.
`B` duplicates a profile as a separate account but never copies its API key or
connection-health state. For local endpoints, the key is optional; if supplied, it is used. Custom
headers cannot contain authorization, cookie, token, API-key, or secret headers;
do not place secrets in custom header values.

The separate Python coding assistant already supports named endpoint profiles,
arbitrary compatible base URLs, model discovery/selection, and per-profile
saved credentials. Its credentials use the protected local credentials file
described below rather than the Rust app's OS keyring.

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

## Academic outcomes and generation recovery

Schema v6 adds cognitive levels (remember, understand, apply, analyze,
evaluate, create) and measurable success criteria to learning outcomes.
Existing outcome rows retain their descriptions and receive the safe
`understand` cognitive-level default; their success criteria remain empty until
they are explicitly authored. New outcomes require non-empty success criteria.

Schema v7 adds persistent generation jobs and stage/item checkpoints. Lesson
content generation now records its request before contacting the existing AI
provider, saves a completed model response as a checkpoint, validates it, and
atomically commits draft sections, checkpoint persistence, actual saved-item
progress, and job completion. A failed, cancelled, or interrupted response
does not replace accepted lesson sections. On startup, an interrupted running
job is moved to paused; opening that lesson and pressing `G` resumes from its
saved response when available, or retries the saved request. `Shift+R` starts
a new supplementary generation. The lesson reader reports resumable status,
stage, persisted item counts, and the most recent error.

This recovery workflow currently covers lesson-content jobs only. Course-plan
generation and blueprint approval are still session-based; progressive
generation of all course lessons, automatic exponential-backoff retries,
source-grounded validation, RAG, and sandboxed practice execution are not yet
implemented. Generation checkpoints preserve completed AI responses, but do
not claim academic correctness.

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
endpoint from the command palette to leave demo mode. Project-local shell input
(`! command`) requires an explicit one-time approval and is disabled in Plan
mode. File operations are confined to the opened project root.

The Python assistant has separate Build, Tutor, and Chat sessions. `Ctrl+A`
cycles agents; `/agent build`, `/agent tutor`, and `/agent chat` select one
directly. Build is the only agent with project tools. Chat can include an
explicit `@path` in a prompt; Tutor receives course data only. Build/Plan
switching, project analysis, shell commands, editing, export, and project setup
are restricted to Build. Plan offers read-only model tools; proposed writes and
shell commands require explicit approval before execution.

`/settings` opens the settings center. Choose the active agent and save to
update the current session, top badge, sidebar, status bar, and startup default.
`Ctrl+O` or `/sessions` opens every saved session, newest first; filter by
Build, Tutor, Chat, or all sessions and fuzzy-search the session title.

The default provider profile is Freemodel at `https://freemodel.in/v1`. Press
`Ctrl+P`, choose **Configure provider**, enter a profile name and API base URL,
specify the environment-variable name that contains the API key, then choose a
model from the provider's `/models` response. The application never prompts
for, writes, logs, or stores API-key values. For example, set
`FREEMODEL_API_KEY` in the environment before launching Fanger. Local inference
presets such as Ollama (`http://localhost:11434/v1`) and LM Studio
(`http://localhost:1234/v1`) may omit an API-key environment variable.
Remote endpoints require HTTPS.

In the Python assistant's Provider Marketplace, connect to the same service
more than once to add multiple keys or API bases. Each connection gets its own
profile name (for example, `Groq`, `Groq-2`); edit the name to distinguish
custom endpoints. During chat or course generation, Fanger tries the active
profile first and then the other configured profiles when a request fails
before returning a response. A chat profile that starts streaming a response
is not retried after a disconnect, to avoid duplicating partial answers.
Choose **Add provider** in the Marketplace to enter a custom profile name,
OpenAI-compatible API Base, API key, and model. Keep the provider names
distinct, then use **Test connection** to discover that profile's available
models. Failover order is the active profile first, followed by the other
configured profiles in the order they were added; a backup uses its saved
default model (or its first discovered model), not the active provider's model.

The TOML config holds provider names, API base URLs, optional environment-
variable names, model lists, and settings, but never a key value. Saved API
keys are stored separately in `~/.config/fanger/credentials.toml` as plaintext
under mode 0600 on POSIX. This is a local convenience store, not OS keyring
storage; Termux has no guaranteed keyring integration. Environment variables
take precedence over saved keys, and the settings form shows only the active
source (ENV or SAVED) plus at most the saved key's last four characters.
For users who prefer manual endpoint setup, a local profile can also be added
to the TOML file:

```toml
active_provider = "local"

[providers.local]
base_url = "http://127.0.0.1:1234/v1"
default_model = "your-model-id"
timeout = 60
```

Use `/provider setup` or the command palette to add a profile, `/provider
local` to select one, `/probe` to refresh its model list, and `/models` to pick
a model. Without a configured endpoint and key, deterministic offline demo
responses are used. The demo mode does not contact a provider or modify files.

Use `/sessions` to search and reopen saved conversations across projects;
choosing a conversation also restores its project workspace. `/courses` lists
saved courses with their lesson counts, and `/lessons` lists lessons from every
saved course. Opening a lesson restores its previous Tutor conversation when
one exists, or starts a separate conversation for that lesson.

Tutor courses and progress are stored in a separate versioned SQLite database
under Fanger's user data directory; the Rust Academy database and schema are
unchanged. In the Python assistant's Tutor agent, ask for a course directly
(for example, `می‌خوام دورهٔ راست رو` or `I want to learn English`) or use
`/course build <topic>`. The active AI provider creates a validated 4–12 lesson
curriculum with short beginner lessons, measurable objectives, examples, and
one precisely graded quiz per lesson. The complete course is saved locally
before its workspace opens. `/course workspace` reopens the selected course;
`/courses` and `/lessons` remain available for navigation.

The learning workspace has a lesson list, a lesson pane, and a separate
programming-practice pane. Python examples run only when the learner presses
**Run Python**. On Linux, Bubblewrap isolates execution from project files,
home files, and the network, with CPU, memory, file-size, and output limits.
Package installation is a separate action that requires explicit approval;
it runs in the course-specific lab without project or home mounts. Internet
access is enabled only during that approved package-install operation. If
Bubblewrap is unavailable, code execution is refused rather than run unsafely.

Lesson quizzes keep accepted answers private, use exact normalized matching,
and record their result in the learning progress system. They are short
generated knowledge checks, not a substitute for human-reviewed certification
exams or semantic grading. Tutor context includes the selected lesson and its
mastery score so the next explanation can adapt to progress. `/study
<minutes>` records study time, `/budget <minutes>` sets the daily goal, `/plan`
shows reviews and estimated remaining lesson time, and `/export [path]` exports
progress as JSON without private answer keys or overwriting existing files.
Manual workflows remain available through `/course outline` and
`/lesson material`. In Tutor, `/quiz new <question> => <answer> | <accepted
answer>` defines a manual quiz; `/quiz` runs it without adding the answer to
chat context.

Project tree, glob, grep, and indexing honor `.gitignore`; sensitive
environment files are excluded from AI context. Prompt history is atomically
stored, deduplicated, bounded to 500 prompts, and includes submitted slash and
shell input. Sessions are persisted separately per agent. Provider calls
support streamed text and native function/tool calls where the provider
supports them; unsupported providers currently have no text-based tool-call
fallback. The project index is bounded but does not yet cache incrementally.

Build and Plan also provide model-callable `ask_user`, `update_todos`,
`list_skills`, and `load_skill` tools. Skills are read only from bounded
project-local `SKILL.md` files in `skills/`, `.agents/skills/`,
`.claude/skills/`, `.opencode/skills/`, or `.fanger/skills/`; their contents
are treated as untrusted guidance. Build can propose an `apply_patch` with up
to 20 exact replacements in one file, shown for approval before any write.
These additions do not change provider API keys, base URLs, or profiles.
Remote MCP servers, plugins, browser automation, web search/fetch, unrestricted
host code execution, and autonomous subagents are not enabled. The Python lab
is a bounded educational environment and does not provide a general shell.

Running `python -m fanger` with ProxyChains: the app ignores environment HTTP
proxy variables when ProxyChains is detected, avoiding a duplicate proxy hop. The
project file tree refreshes every three seconds and skips virtualenv, Git, build,
cache and dependency directories. If Provider network requests remain slow, the
proxy at `127.0.0.1:12334` or your ProxyChains chain should be checked separately.

Useful Python assistant shortcuts: `Ctrl+P` opens commands, `/marketplace` or
**Settings → Provider Marketplace** opens the provider catalog, `Ctrl+N` starts a
session, `Ctrl+R` searches prompt history, `Ctrl+A` cycles agents, `Ctrl+B`
toggles context, `Ctrl+T` toggles the Build file tree, `Tab` moves through search
results and `BackTab` moves backward, `N`/`Shift+N` create a file/folder in the
focused tree, `R` renames an entry, `Delete` removes an entry, `Ctrl+S` saves an
open file, `Ctrl+J` inserts a newline, and `Esc` cancels generation or closes a dialog. Slash commands include `/new`,`/sessions`, `/models`, `/provider`, `/probe`, `/agent`, `/courses`,
`/course build`, `/course workspace`, `/course outline`, `/lessons`, `/lesson`,
`/progress`, `/assess`, `/stage`, `/quiz`, `/review`,
`/plan`, `/study`, `/budget`, `/export`, `/analyze`, `/review-ui`, `/theme`,
`/lang`, `/mode`, `/think`, `/cd [path]`, `/undo`, `/share`, `/init`, `/help`,
and `/exit`. `/think` toggles the animated
response indicator (it does not expose private model reasoning); `/cd` accepts
an absolute or current-project-relative folder path and switches to a fresh
conversation rooted there. Reported input/output token usage appears in the
status bar and is saved with each session.

Run Python tests with:

```sh
python -m pytest
```
# fanger-learning-local
