# macOS OTP Agent

A local-first macOS OTP retrieval and autofill agent. A Rust native host reads Apple Messages
(`chat.db`) and Apple Mail (`.emlx`) **read-only**, extracts one OTP with deterministic rules,
and a Chrome MV3 extension fills the field. The extension injects only into HTTPS pages; plaintext
HTTP pages are excluded.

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

## Configuration

All binaries read a complete TOML config file. Pass it explicitly with `--config` / `-c`
(the host defaults to `./config.toml`; installed and menu-bar launches should always pass
an absolute path):

```shell
otp-agent-host --config /absolute/path/to/config.toml get --domain example.com
```

Set `home_dir` to your actual home directory. Other configured paths may use `~/`; it is
expanded with `home_dir` only — no environment variable is read.

Existing `~/.config/otp-agent/config.toml` overrides are no longer read. Copy your values
into a complete config file, then re-run `scripts/install-host.sh --config <path>` so Chrome's
native-host wrapper embeds the new path.

## Full Disk Access

1. Open **System Settings → Privacy & Security → Full Disk Access**.
2. Add your terminal application and toggle it on.
3. Restart the terminal.

Without this grant, the agent cannot open `chat.db` or the Mail store and will report
the appropriate error.

## Menu-bar App

A menu-bar status app built as a Rust tray binary. It shows whether the agent is running,
whether Chrome is connected, the per-source access status for Messages, Mail, and Gmail,
and the configured domain-to-alias registry (read-only). The app never displays OTP values.

```shell
# Build and run the menu-bar app
cargo build -p otp-menubar
./target/debug/otp-menubar --config /absolute/path/to/config.toml --config /absolute/path/to/config.toml
```

The tray app probes source access on each refresh tick and writes its probe results to
`default_status_path` (the status file). The native host writes
`host_last_seen_at` and per-retrieval metadata during each Chrome-initiated retrieval
(future). The app derives agent running/stopped and Chrome connection state from
`host_last_seen_at` freshness.

Gmail status is derived from the configured token path (`default_gmail_token_path`)
on every probe: `ok` when the token file exists and is readable, `unavailable` when
it exists but cannot be read, `not configured` when it is absent. The derivation is
config/file presence only — never a network probe.

The configured domain aliases are listed at the bottom of the menu, read from
`default_registry_path` on every refresh tick.
The registry is re-read from disk each time, so editing the file is reflected the next
time the menu rebuilds — no cached copy. The menu never edits the registry; editing is
a direct file change.

## Layout

```
crates/
  core/       … otp-core: types, errors, extraction engine, domain registry
  readers/    … otp-readers: Messages & Mail source readers
  host/       … otp-host: CLI & Native Messaging host binary
apps/
  menubar/    … otp-menubar: menu-bar tray status app
docs/tla/     … TLA+ spec and config
scripts/      … tlc.sh runner
extension/    … Chrome MV3 extension (separate ticket)
```

## Domain Registry

The domain registry maps website hostnames to sender and brand aliases. The agent uses
it to decide whether a message or email came from the right sender for a given website.

### Format

The registry is a TOML file named by `default_registry_path`.
An example lives at `example.domains.toml`.

```toml
[domains]
"accounts.example.com" = ["Example Inc", "example.com"]
"login.example.org" = ["Example Org", "example.org"]
```

- **Keys** are hostnames (normalized: lowercase, no port, no trailing dot).
- **Values** are arrays of alias strings. Every domain needs at least one alias.
- Alias strings are matched case-insensitively.

### Matching rules

**Email senders** (`noreply@example.com`): the `From:` domain is extracted and matched
against each alias. A match succeeds when the domain equals an alias exactly, or when it
is a dot-boundary subdomain of an alias (e.g. `mail.example.com` matches alias `example.com`).

**SMS senders** (`Example Security`): the sender ID is matched by whole-word token
containment on alphanumeric boundaries (case-insensitive) against each alias.

**Explicit association required.** When the sender does not itself contain the website
domain, an explicit domain-to-sender alias entry is required. Without one, the sender
will not match.

### Broad-alias rejection

The following words (and their case variants) are reserved and cannot be used as
aliases because they appear in too many unrelated messages:

`code`, `login`, `verify`, `otp`, `password`, `pin`, `auth`, `signin`,
`signup`, `register`, `secure`, `security`, `confirm`, `account`, `access`,
`unlock`, `reset`

The agent rejects any registry that contains a broad alias on load.

### Validation

Validate a registry file before use:

```shell
# The binary is built as otp-agent-host
cargo run --bin otp-agent-host -- --config /absolute/path/to/config.toml registry validate /absolute/path/to/domains.toml
```

Load errors are reported with approximate line numbers.
