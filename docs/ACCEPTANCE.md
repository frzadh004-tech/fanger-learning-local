# Python Assistant Acceptance Checklist

Status definitions: **PASS** means the requirement is implemented and has
focused evidence; **PARTIAL** means a usable foundation exists but acceptance
behavior is incomplete; **UNVERIFIED** means final automated validation has not
been run after the latest code changes.

| Phase | Requirement | Status | Evidence / remaining work |
|---|---|---|---|
| 0 — Audit | Preserve the Rust application and its learning database | PASS | Python tutor uses a separate versioned SQLite file; no Rust schema/source changes are part of this work. Final Rust format, 82 tests, and strict Clippy all passed. |
| 0 — Audit | Record current Tutor ground truth and implementation decisions | PASS | `docs/AUDIT.md` records current Tutor storage, interactions, and missing requested behaviors. |
| 0 — Preconditions | Agent settings update runtime surfaces and persist the default | PASS | Textual Pilot regression covers selection, header badge, sidebar, status line, and config reload. |
| 0 — Preconditions | Ctrl+O and `/sessions` list all agents newest-first with filters and fuzzy search | PASS | Textual Pilot covers all-agent listing, per-agent filtering, fuzzy title search, and persisted recency sorting. |
| 0 — Preconditions | Project-file reading failures and malicious content cannot crash or corrupt rendering | PASS | Binary/oversized file, bounded scans, worker failure, literal Rich markup, and subsequent-turn tests. |
| 0 — Credentials | Provider keys come only from environment variables | PASS | Setup accepts variable names only; unit test confirms the secret is not stored in a credentials file or TOML. |
| 1 — Reliability | Atomic bounded prompt history, reverse search, draft restoration, and duplicate handling | PASS | Atomic 500-entry history, deduplication, Ctrl+R filtering, and unsent-draft preservation are covered by unit and Textual Pilot tests. |
| 1 — Reliability | Consistent Git ignore rules and sensitive-file protections | PASS | `pathspec` backs tree, glob, grep, and index filters; focused tests cover negation and sensitive files. |
| 1 — Reliability | Batch streaming renders and persist during generation | PASS | Stream updates are time-batched and saved periodically, with final persistence on terminal states. |
| 2 — Providers | Configure base URL, discover models, select one, and connect; include local provider choices | PARTIAL | Setup accepts an environment-variable name (never the key value), defaults to freemodel, and offers OpenAI/freemodel/Ollama/LM Studio/llama.cpp presets. Model-list fallback is available; complete model/tool capability probing and live Freemodel smoke remain unverified. |
| 2 — Providers | Named profiles, typed streaming events, and capability probe | PARTIAL | Profiles, typed text/tool-call events, model probe, and basic retries exist. Missing multiline SSE handling, 408 retries, and unsupported-provider text tool-call fallback. |
| 2 — Providers | Surface sanitized provider errors | PARTIAL | Known secrets and bearer/key-shaped values are redacted; broader logging and provider failure tests are still needed. |
| 3 — Agents | Separate Build, Tutor, and Chat identity and conversation histories | PASS | Agent prompts are distinct; a Textual Pilot test verifies switching away and restoring Build-only history. |
| 3 — Agents | Tutor and Chat cannot access project files or shell by default | PASS | Tutor/Chat prompts exclude project memory, neither receives model tools, Chat requires explicit `@path`, and the shell guard is tested. |
| 3 — Build tools | Read-only Plan tools, approval-backed writes, and shell approval | PARTIAL | Plan exposes read schemas; Build mutations require approval and are compare-before-write. Text-call fallback and full cancellation/rejection tests remain. |
| 3 — Build tools | Every provider tool call receives exactly one tool result | PARTIAL | Normal, rejected, and cancellation results are represented; cancellation during multi-call approval needs a dedicated integration test. |
| 3 — Build tools | Interactive questions, todo updates, local skills, and atomic multi-edit patches | PARTIAL | Plan/Build expose question, task-list, and bounded local-skill tools; Build patches prepare 1–20 exact edits as one approval-backed file proposal. Remote MCP/plugins, browser/web tools, unrestricted host execution, and autonomous subagents remain intentionally unavailable. |
| 4 — Project UX | Bounded project index and concrete UI review context | PARTIAL | Bounded scanner and UI-source excerpts exist; no incremental cache, LOC/framework/symbol inventory, git context, or manifest/test-command extraction. |
| 4 — Project UX | Slash commands work in both home and conversation prompt without focus theft | PASS | Focus/history initialization now runs once at mount rather than on every text change; home slash selection and reverse history are covered by Textual Pilot tests. |
| 4 — Project UX | Live slash suggestions, palette actions, and temporary theme previews | PARTIAL | Keyboard-navigable inline suggestions and temporary theme previews are tested; language preview remains incomplete. |
| 5 — Tutor | Persistent courses, lessons, progress, stages, and review queue | PARTIAL | Versioned schema v4 stores course curricula, short lesson content, objectives, code examples, quizzes, self-assessment, stage progression, review intervals, and study logs. |
| 5 — Tutor | Generated course, short lessons, split-pane practice, and lesson quizzes | PARTIAL | Natural-language course requests and `/course build <topic>` create validated 4–12 lesson curricula. The workspace separates lesson content from a Python practice pane; quiz results update progress using private exact-match answers. Bubblewrap runs examples without project/home mounts or network; package installs require approval. Semantic grading, multi-question exams, adaptive re-generation, and full offline generation remain incomplete. |
| 5 — Tutor | Exams, streaks, study-time budgets, estimates, export, and complete offline demo flows | PARTIAL | `/study`, `/budget`, `/plan`, and `/export` provide persisted manual study logs, streaks, budget estimates, remaining lesson-time estimates, and answer-key-free JSON export. Exams and a complete offline learning flow remain unimplemented. Storage, migration, command integration, and export privacy have focused tests. |
| Final | Python suite and Rust fmt/test/strict Clippy pass on final tree | PASS | Python: 77 passed. Rust: prior validation passed `cargo fmt --check`, 93 tests, and strict `cargo clippy --all-targets --all-features -- -D warnings`. No Rust files changed in the course-learning work. |

Focused Python checks additionally cover Tutor quiz grading without adding the
answer to conversation history, migration from tutor database versions 1 and
2, study streak/budget calculations, course time estimates, answer-key-free
progress export, validated course outlines, lesson materials, and Tutor slash
command integration.
