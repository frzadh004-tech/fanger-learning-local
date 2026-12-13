# Python Assistant Ground-Truth Audit

Audit scope: the independent Python `fanger/` package, its tests and packaging,
the root README, the pinned Textual APIs used by the app, and the Rust
curriculum repositories and schema. The Rust application remains a separate
product and must not be replaced or migrated as part of the Python assistant.

## Repository baseline

- The working tree was clean at audit start on `main`; the recent history is a
  sequence of implementation commits (`part4` through `part8`).
- Python targets 3.11+, pins Textual 8.2.8 and httpx 0.29.0, and uses
  `pathspec` for Git ignore rules. The Python package runs independently with
  `python -m fanger`; tests live in `tests/test_fanger.py`.
- `fanger/app.py` currently combines UI layout, session routing, prompt
  handling, slash actions, file viewing, and provider streaming in one large
  module. It needs decomposition as agent routing and learning workflows grow.
- The Rust application uses a separately versioned SQLite schema (current
  schema version 4). Existing learning tables include courses, lessons,
  lesson sections and drafts, progress, assessments/submissions/evaluations,
  reviews, and learning sessions. Repositories already model teaching stages,
  learner progress and lesson context. The Python tutor should reuse these
  concepts and must not make unversioned changes to Rust storage.

## Python behavior observed

| Area | Ground truth |
|---|---|
| UI | Textual shell with responsive layouts, themes, English/Persian strings, command and selection palettes, live slash suggestions, and temporary theme previews. Agent-specific capabilities are partly gated in the app. |
| Agents | `build`, `tutor`, and `chat` have distinct identities and prompts; sessions are saved per agent and switching restores each agent's latest project session. Tutor/chat do not receive project prompt context or model tools. |
| Providers | Named OpenAI-compatible profiles, environment-variable key references, model selection/probing, and local Ollama/LM Studio/llama.cpp presets exist. Secret values are read only from the process environment and are not entered or persisted by the UI. Tool policy supports auto/on/off; multiline SSE, complete capability probing, 408 retries, and unsupported-provider text fallback remain incomplete. |
| Tools and permissions | Native tool calls expose project reads, proposed writes/edits, and approved shell execution in Build. Plan offers read-only definitions. File and shell proposals require approval; cancellation attempts to close pending approval and produce tool results. The offline demo does not yet script tool proposals. |
| Project boundary | `ProjectSandbox` blocks traversal, `.git`, and symlink escapes. Sensitive environment files are excluded from AI context. `pathspec` applies Git ignore rules to tree, glob, grep, and indexing. |
| Commands | Slash parsing, a command registry/palette, keyboard-navigable inline suggestions, theme selection/preview, provider configuration/selection, agent selection, project analysis, and tutor commands exist. A focus-stealing/history-notification bug in the text-change handler was moved to one-time mount initialization. Language selection in a preview palette remains incomplete. |
| Prompt history | Separate atomic storage validates JSON, is bounded to 500 prompts, deduplicates entries, and records submitted prompts including slash and shell input. Ctrl+R reverse search and unsent-draft preservation are implemented; navigation has focused tests pending. |
| Sessions and streaming | Atomic session JSON stores agent/course/lesson/project metadata. Stream updates are batched and persisted periodically; completion, failure, and cancellation flush state. Agent switching restores the latest matching session. `Ctrl+O` and `/sessions` show all saved sessions newest-first with agent filters and fuzzy title search. |
| Tutor and learning data | A separate versioned Python SQLite store supports manually outlined courses, validated lesson objectives/material, progress, self-assessments, teaching stages, spaced review, manually authored micro-quizzes with separate answer keys and exact grading, manual study logs, daily budgets, streaks, lesson-time estimates, and answer-key-free progress exports. The tutor remains primarily a model-guided conversation flow; provider-generated curricula, structured assessment items, adaptive remediation, exams, and complete offline demo flows remain incomplete. Rust schema remains unchanged. |
| Errors and configuration | TOML contains API-key environment-variable names only; key values are read from the environment and never persisted by the app. Config schema v2 makes a timestamped backup before migration. Redaction covers active environment credentials and common key patterns. Settings can persist the default active agent and configure providers. |
| Documentation | README now explains Python setup, provider profiles, agent controls, safety boundaries, current tutor scope, and known gaps. `docs/ACCEPTANCE.md` tracks implementation status and test evidence. |

## Tutor baseline before replacement

The existing Tutor is a model-guided conversation agent with course context,
not a structured course builder. It stores courses, ordered lessons, lesson
objectives/content, learner progress, assessment records, a teaching-stage
state machine, a basic review interval, and tutor conversation pointers in a
separate versioned SQLite database. Learners can author micro-quizzes with
separate answer-key storage and exact normalized grading. `/courses`,
`/lessons`, and `/sessions` provide saved-content browsing and conversation
restoration. The deterministic demo responds conversationally; it does not
provide an offline curriculum template or an executable lesson loop.

The requested structured course outline and module/lesson schema, learner-
visible lesson-item files separated from answer keys, multi-type deterministic
and rubric grading, hint/credit ladder, adaptive diagnosis and backtracking,
module/series exams, strict/soft gating, mastery/SRS scheduling, daily plan,
progress tree, export, and learner simulator do not exist in this baseline.
Tutor commands currently cover course/lesson CRUD or selection, self-
assessment, stage changes, basic review/progress, and authored quizzes.

## Phase 0 precondition findings

- Agent selection existed as `/agent`, Ctrl+A, and a session context; there
  was no general settings screen. Selecting the already-active agent returned
  before syncing `default_agent` to persistent configuration. The new settings
  center saves that choice and refreshes the header badge, sidebar, and status
  line.
- `/sessions` previously opened a title search but had no agent filter or
  fuzzy matching. It is now a newest-updated-first picker for all agents,
  exposed by Ctrl+O and `/sessions`.
- File tools could decode arbitrary bytes as UTF-8, recursive grep/index could
  visit an unbounded tree, and project-tool failures inside a response task
  could escape that task. Tool output and user text also reached Rich `Static`
  widgets with markup enabled. Project operations are now bounded and run as
  Textual workers; binary/oversized reads fail as tool results, while user and
  tool text is rendered literally.
- Provider setup previously accepted and stored API-key values in a local
  credentials file. It now accepts only an environment-variable name, and the
  runtime reads the secret from the environment. The obsolete credentials
  storage module is removed. Existing user credential files are not opened or
  deleted by the app.

## Current verification status

- Python suite: `65 passed` with the workspace virtual environment.
- Phase 0 regressions cover same-agent settings persistence, all-agent/fuzzy
  session selection, bounded binary/oversized file reads, literal Rich markup,
  provider environment-key setup, and subsequent chat turns after tool failures.
- Rust validation: `cargo fmt --check`, `cargo test -q` (`82 passed`), and
  strict all-target/all-feature Clippy passed. No Rust files were changed.
- The acceptance table in `docs/ACCEPTANCE.md` is authoritative for completed,
  partial, and unverified requirements.

## Verified Textual API constraints

The installed version matched the project pin, Textual 8.2.8. Runtime
introspection confirmed:

- `TextArea` accepts `placeholder` in its constructor and exposes `text`;
  `insert(text, location=None, ...)` inserts at a TextArea location.
- `OptionList.clear_options()`, `add_option(Option | VisualType | None)`, and
  the `highlighted` reactive are available.
- `DirectoryTree.filter_paths(Iterable[Path])` is the supported filtering
  extension point.
- `VerticalScroll.scroll_end(...)` is synchronous.
- `Markdown.update(...)` returns `AwaitComplete`; `Static.update(...)` is
  synchronous.
- `App.register_theme(Theme)`, `App.push_screen_wait(...)`, `ModalScreen.dismiss`,
  and `App.theme` are available in the pinned API.
- Responsive visibility is currently driven by resize events; the attempted
  CSS `@media` syntax is not accepted by this version.

## Initial implementation order

1. Restore authenticated provider calls and make local history, streaming
   persistence, rendering, and ignore semantics reliable.
2. Introduce provider profiles and structured stream events before agent
   routing; retain secret redaction and explicit failure reporting.
3. Add independent `build`, `tutor`, and `chat` contexts and session metadata.
4. Build approval-backed tool execution, project review/indexing, and richer
   command/theme interactions.
5. Add a persistent, adaptive tutor model informed by the existing Rust
   academic vocabulary and learning workflow.
6. Finish with compatibility tests, acceptance mapping, and README updates.

Each phase should preserve the existing Rust application and its test suite.
