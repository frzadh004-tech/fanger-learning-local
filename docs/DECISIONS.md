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

## Provider and agent architecture

- The default provider is the `freemodel` preset at
  `https://freemodel.in/v1`; API keys are entered in the provider setup UI and
  stored in a separate user-local credential file with owner-only permissions.
  TOML, sessions, and prompt history never contain key values. Existing
  environment-variable profiles remain supported as a fallback. Existing
  on-disk config is upgraded to schema v2 only after a timestamped backup is
  made.
- Local endpoint presets may omit a key. Redaction includes the active saved
  key before prompt/history/session persistence, provider error display, and
  streamed output storage.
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
  SQLite database rather than the Rust Academy database; draft/accepted course
  content and private assessment answer keys remain to be implemented.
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
