# Python Assistant Implementation Decisions

## Scope and compatibility

- Keep the Rust/Ratatui learning application as the primary, independent
  product. The Python/Textual assistant remains a separate package with its
  own config, session storage, and project-root sandbox.
- Reuse Rust's domain vocabulary (course, module, chapter, lesson, section,
  progress, mastery, assessment, review, teaching stage) in the Python tutor.
  Do not point the Python app at Rust's SQLite file or alter Rust schema.
- Preserve existing command IDs and the current keyboard behavior unless a
  specific new interaction replaces it.
- Keep saved lessons/courses in the existing Python SQLite store during tutor
  replacement. Add the new schema alongside the existing tables only after a
  versioned migration plan; never modify the Rust Academy schema.
- Session recency is based on a persisted `updated_at` timestamp, while
  `created_at` remains the immutable creation time. Older session JSON files
  without `updated_at` use the dataclass default during loading.
- Provider keys may be entered in Settings → Provider and are saved locally
  in `credentials.toml`, with environment variables remaining the higher-
  priority optional source. This reverses the earlier environment-only decision
  because the app is used on devices and desktops where launching with a shell
  variable is inconvenient. The trade-off is that the key is stored as
  plaintext on disk (protected as mode 0600 on POSIX); no OS keyring is
  guaranteed, especially on Termux. `config.toml`, sessions, prompt history,
  exports, logs, notifications, and tracebacks must never contain the key.
  Legacy `api_key` fields are migrated once to credentials storage after a
  `config.toml.bak` backup.

## Provider and agent architecture

- The default provider is the `freemodel` preset at
  `https://freemodel.in/v1`; provider keys are read only from environment
  variables named in the provider profile. The UI accepts the variable name,
  never a secret value, and no provider secret is persisted, logged, or
  committed. Config schema v2 is upgraded only after a timestamped backup is
  made.
- Local endpoint presets may omit a key. Redaction includes active environment
  credentials before prompt/history/session persistence, provider error
  display, and streamed output storage.
- Provider tool capability policy is `auto`, `on`, or `off`, separate from
  the last discovered capability. Model IDs are discovered from the endpoint;
  no model name is treated as a provider fact until returned by `/models`.
- Represent provider output as typed events (text deltas, tool-call deltas,
  usage/completion, and errors) rather than mixing tool execution into HTTP
  parsing. Keep provider adapters responsible for transport and event
  normalization.
- Model `build`, `tutor`, and `chat` as separate agent configurations and
  session contexts. Only the build agent may request project mutation tools;
  tutor/chat receive no project prompt context, write, or shell tools. Chat may
  receive only files the user explicitly attaches with `@path`.
- Gate every mutation and shell execution through a user-visible approval
  decision. Plan/read-only mode must reject writes regardless of model output.
- Expose interactive questions, per-conversation todo updates, and project-local
  Markdown skills in Build/Plan. Skill files are untrusted context, size-bounded,
  Git-ignore-aware, and may not override permission or safety policy. A
  multi-edit patch remains one compare-before-write proposal requiring approval.
- Do not add remote MCP/plugin execution, browser automation, web fetching,
  arbitrary code execution, or autonomous child agents without an explicit
  security and permission design.
- Do not log API-key values or raw provider payloads. Redact credentials and
  surface actionable, sanitized errors rather than success-shaped fallbacks.

## Project safety and persistence

- Use `pathspec`'s Git wildmatch implementation for `.gitignore` semantics in
  project tree, glob, grep, and future project indexing. Keep sandbox root,
  symlink, `.git`, and sensitive-file protections as independent checks.
- Keep prompt history bounded at 500 entries, atomically replaced, and
  deduplicated. Preserve an editor's unsent draft while browsing history.
- Continue using atomic session-file replacement; batch writes during streams
  and always flush on completion, cancellation, and failure.
- Avoid rendering each individual provider token. Batch Markdown updates by
  a short elapsed-time threshold and flush the last pending content.

## UI and learning

- Add live slash completion as an in-context aid; typing a slash command must
  remain ordinary editor input until the user submits it.
- Theme previews must be temporary; only an explicit selection persists a new
  theme.
- Tutor storage must preserve learner progress and make mastery/review
  scheduling deterministic and testable. It uses a separate versioned Python
  SQLite database rather than the Rust Academy database. Draft/accepted course
  content and richer structured assessments remain to be implemented.
- Tutor study time is self-reported through `/study`; daily entries aggregate
  by UTC calendar date and streaks tolerate the current day not being logged
  yet. Daily budgets and lesson time estimates are bounded to 1–1440 minutes.
  Progress exports omit private quiz answer keys and use exclusive file
  creation so an existing export cannot be overwritten accidentally.
- Manual course outlines are created atomically with 1–50 ordered, unique
  lesson titles. Lesson material requires 1–10 distinct objectives and
  non-empty content bounded to 50 KB; outlines and material remain available
  offline while provider-generated curricula are still out of scope.
- Keep English and Persian translation keys in parity and verify compact
  terminal layouts through Textual pilots.

## Verified dependency/API choices

- Pin dependencies in `pyproject.toml` and `requirements.txt`; add
  `pathspec` for correct ignore behavior rather than maintaining a partial
  custom `.gitignore` parser.
- Use only Textual 8.2.8 APIs verified in `docs/AUDIT.md`. In particular,
  scroll operations are synchronous and Markdown updates should be batched.
- Use Python's standard-library SQLite support for tutor data; keep this
  versioned database separate from JSON conversation sessions and Rust storage.
