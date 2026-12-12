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
| Providers | Named OpenAI-compatible profiles, a setup wizard with masked in-app API-key entry, model selection/probing, and local Ollama/LM Studio/llama.cpp presets exist. Keys are kept in a separate owner-only local credential file, not in TOML, sessions, or prompt history; old environment-variable profiles remain a fallback. Tool policy supports auto/on/off; multiline SSE, complete capability probing, 408 retries, and unsupported-provider text fallback remain incomplete. |
| Tools and permissions | Native tool calls expose project reads, proposed writes/edits, and approved shell execution in Build. Plan offers read-only definitions. File and shell proposals require approval; cancellation attempts to close pending approval and produce tool results. The offline demo does not yet script tool proposals. |
| Project boundary | `ProjectSandbox` blocks traversal, `.git`, and symlink escapes. Sensitive environment files are excluded from AI context. `pathspec` applies Git ignore rules to tree, glob, grep, and indexing. |
| Commands | Slash parsing, a command registry/palette, keyboard-navigable inline suggestions, theme selection/preview, provider configuration/selection, agent selection, project analysis, and tutor commands exist. A focus-stealing/history-notification bug in the text-change handler was moved to one-time mount initialization. Language selection in a preview palette remains incomplete. |
| Prompt history | Separate atomic storage validates JSON, is bounded to 500 prompts, deduplicates entries, and records submitted prompts including slash and shell input. Ctrl+R reverse search and unsent-draft preservation are implemented; navigation has focused tests pending. |
| Sessions and streaming | Atomic session JSON stores agent/course/lesson/project metadata. Stream updates are batched and persisted periodically; completion, failure, and cancellation flush state. Agent switching restores the latest matching session. |
| Tutor and learning data | A separate versioned Python SQLite store supports courses, lessons, progress, self-assessments, teaching stages, a basic spaced-review schedule, and manually authored micro-quizzes with separate answer keys and exact grading. Generated outlines/content, semantic grading, remediation, exams, export, and time-budget/streak features remain incomplete. Rust schema remains unchanged. |
| Errors and configuration | TOML contains no API key values. Config schema v2 makes a timestamped backup before migration. Redaction covers the active saved key, current `*_API_KEY` values, and common key patterns. A full multi-section settings screen and OS keyring integration remain incomplete. |
| Documentation | README now explains Python setup, provider profiles, agent controls, safety boundaries, current tutor scope, and known gaps. `docs/ACCEPTANCE.md` tracks implementation status and test evidence. |

## Current verification status

- Python suite: `29 passed`; focused UI checks also cover separate agent
  sessions, slash selection, reverse history search, draft restoration, and
  quiz answer isolation.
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
