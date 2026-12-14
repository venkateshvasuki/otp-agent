# AGENTS.md

Rules for coding agents working in this repository. Read this file before you change anything.

## What this is

A local-first macOS OTP retrieval and autofill agent. A Rust native host reads Apple Messages
(`chat.db`) and Apple Mail (`.emlx`) **read-only**, extracts one OTP with deterministic rules, and a
Chrome MV3 extension fills the field. `docs/DESIGN.md` and its rendered page `index.html` are the design —
read both, edit neither.

## Commands

Run these exactly. They are the same checks the tickets use.

- Build: `cargo build --workspace`
- Test: `cargo test --workspace`
- Lint: `cargo clippy --workspace --all-targets -- -D warnings`
- Format check: `cargo fmt --all -- --check`
- Types and borrows, fast: `cargo check --workspace --all-targets`
- TLA+ spec: `./scripts/tlc.sh`
- Extension: `npm --prefix extension ci && npm --prefix extension test`

Run one cargo or npm command at a time. This machine is shared with other agents, so never run a build or a
test concurrently with theirs. (`cargo test` keeps its default test threads.)

## Layout

- One crate per concern. The directory and the package name differ:

  | Directory | Package | Kind |
  | --- | --- | --- |
  | `crates/core` | `otp-core` | library |
  | `crates/readers` | `otp-readers` | library |
  | `crates/host` | `otp-host` | binary |
  | `apps/menubar` | `otp-menubar` | binary |

  So a path is `crates/core/src/...` and a command is `cargo test -p otp-core`.
- Library code lives in each crate's `src/`. `otp-host` builds the binary (`crates/host/src/main.rs`);
  `otp-core` and `otp-readers` are the libraries. Integration tests live in `crates/<dir>/tests/`; unit tests
  live beside the code under `#[cfg(test)]`.
- Test fixtures live in `crates/<dir>/tests/fixtures/`. They are synthetic only — never commit a real OTP, a
  real message body or any real mail content (design §10).
- The Chrome extension lives in `extension/`. The TLA+ spec lives in `docs/tla/`.
- Do not create new crates or features without asking.

## Rust rules

### Safe Rust by default — `unsafe` is a last resort

- Write safe Rust. Use `unsafe` only when there is genuinely no safe alternative and no safe abstraction
  expresses the operation.
- Every crate starts with `#![forbid(unsafe_code)]`. A crate that truly needs `unsafe` is an explicit,
  reviewed exception: drop the forbid for that crate only, add `#![deny(unsafe_op_in_unsafe_fn)]`, and justify
  it in the PR body with the reason no safe approach works.
- Never add `unsafe` to make a check, a test or a borrow error go away. Change the design instead.
- Before reaching for `unsafe`, try these safe tools in order:
  1. a better ownership model (`&` vs owned, narrower borrows);
  2. `Rc`/`Arc` with `RefCell`/`Mutex` — only where sharing is genuinely required;
  3. the standard library's safe APIs (`std::fs`, `std::io::Read`, slices, iterators);
  4. a well-known crate that wraps the unsafe boundary (`bytemuck`, `zerocopy`) rather than hand-written casts.
- Any `unsafe` block must carry a `// SAFETY:` comment naming the invariant and why it holds, and must ship
  with a test that exercises it.

### Correctness and style

- Return `Result` from fallible functions. Do not `unwrap()` or `expect()` in library code; keep them for
  tests and for genuinely unreachable states, with a message.
- Prefer `&str` and `&[u8]` over `String` and `Vec<u8>` for parameters that do not need ownership.
- Do not sprinkle `clone()` to satisfy the borrow checker. Fix the ownership or the signature instead.
- Document every public item with `///`.
- Comments: default to none. Only a non-obvious *why*, one line, a few words. No ticket numbers, no TODOs.
- Run `cargo fmt` before you finish a task.

### Type safety

- Closed sets of values are enums, not strings. Never make a category field a `String` and
  never discriminate by matching on message strings.
- Strings exist only for logging, error messages, and user-authored data (domains, aliases,
  keywords).
- Convert at boundaries: CLI arguments via clap `ValueEnum`, JSON via serde enums whose
  `rename_all` keeps the wire strings stable. Parse into enums as early as possible.
- Discriminate on typed fields (`RetrievalOutcome.error`), never on display strings
  (`RetrievalOutcome.message`).

### Configuration over hardcoding

- Tunable values — rates, timeouts, caps, limits, defaults, paths — live in
  `config.toml` with committed defaults and are read through `Config`. No
  magic numbers or `const` tunables in source.
- Constants that define protocol or file format (code-length bounds, the
  Apple epoch, the error catalog) stay in code — they are not operator-tunable.

### Borrow checker

- On a lifetime error, find the cause and make the smallest change: narrow a borrow, take ownership, or change
  a signature. Do not widen a lifetime to `'static`, and do not paper over the error with `clone()` or
  `Rc<RefCell<T>>` unless you can justify it in one line.

### Verification loop

Never accept generated code without the full chain: `cargo check --workspace --all-targets`, then
`cargo test --workspace`, then `cargo clippy --workspace --all-targets -- -D warnings`, then
`cargo fmt --all -- --check`. For a failing test, run `cargo test <name> -- --nocapture` and fix the root
cause, not the symptom. Watch for changes that loosen trait bounds, widen lifetimes, or replace a concrete
error type with `Box<dyn Error>` just to make `?` compile.

## Project rules (from the design)

- **Read-only sources.** Never write to `chat.db` or the Mail store, and never copy them elsewhere.
- **No OTP on disk or in logs.** No code may be written to logs, files, telemetry or debug output. Implement
  `Debug` by hand wherever a code could leak.
- **Deterministic parsing only.** No LLM, no network calls for extraction.
- **Fail closed.** Fill only when the merged candidate set yields exactly one valid code. Never guess between codes.
- **Never auto-submit** a form.
- **No localhost HTTP server.** Native Messaging is the only browser transport.
