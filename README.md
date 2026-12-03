# macOS OTP Agent

A local-first macOS OTP retrieval and autofill agent. A Rust native host reads Apple Messages
(`chat.db`) and Apple Mail (`.emlx`) **read-only**, extracts one OTP with deterministic rules,
and a Chrome MV3 extension fills the field.

## Requirements

- macOS with **Full Disk Access** granted to the terminal (or the host binary) — the agent
  reads `~/Library/Messages/chat.db` and `~/Library/Mail/`, both of which are protected.

## Checks

| Check | Command |
|---|---|
| Build | `cargo build --workspace` |
| Test | `cargo test --workspace` |
| Lint (no warnings) | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all -- --check` |
| Type-check (fast) | `cargo check --workspace --all-targets` |
| TLA+ spec | `./scripts/tlc.sh` |

The TLA+ spec in `docs/tla/OTPAgent.tla` models the retrieval lifecycle and 11 invariants —
run `./scripts/tlc.sh` to verify.

## Full Disk Access

1. Open **System Settings → Privacy & Security → Full Disk Access**.
2. Add your terminal application and toggle it on.
3. Restart the terminal.

Without this grant, the agent cannot open `chat.db` or the Mail store and will report
the appropriate error.

## Layout

```
crates/
  core/       … otp-core: types, errors, extraction engine, domain registry
  readers/    … otp-readers: Messages & Mail source readers
  host/       … otp-host: CLI & Native Messaging host binary
docs/tla/     … TLA+ spec and config
scripts/      … tlc.sh runner
extension/    … Chrome MV3 extension (separate ticket)
```
