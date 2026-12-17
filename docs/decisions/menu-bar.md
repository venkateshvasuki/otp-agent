# Decision — menu-bar stack and status transport

Ticket: VAS-74. Gates VAS-75 (running/stopped and per-source status) and VAS-76
(configured domain aliases). Status: **accepted by owner, 2026-12-13.**

## Context

DESIGN §9 Phase 6 calls for a small menu-bar application showing agent
running/stopped, Messages/Mail/Gmail access status, Chrome connection status,
configured domain aliases, and recent per-source retrieval status — and it
never displays OTPs. Design §7 forbids a network-accessible API. Design §8
chooses Rust for the core service, allows a LaunchAgent "only if needed", and
sets the guiding constraint: keep the system small.

## Decision

1. **Stack: a Rust tray app**, built in this workspace as a new binary crate
   alongside `otp-core`/`otp-readers`/`otp-host`.
2. **Status transport: a status file.** Status is a small JSON document at the
   configured `default_status_path` (originally `~/.config/otp-agent/status.json`),
   written atomically (write a uniquely
   named temp file in the same directory, then rename), created with mode
   `0600`, and read by the tray app on its refresh tick.
3. **Writers and field ownership.** The tray app probes source access itself
   on each refresh — read-only checks against `chat.db` and the Mail store,
   new code — and owns the access-state fields plus its own probe timestamp.
   The native host owns the per-retrieval metadata and a `host_last_seen_at`
   timestamp, written during each Chrome-initiated retrieval. Gmail access
   status is derived from config and OAuth token presence
   (`ok`/`unavailable`/`not_configured`), with no network probe; VAS-73's
   read-only Gmail reader refines it when it lands.
4. **What freshness means.** Because no resident daemon exists, "agent running
   / stopped" and "Chrome connection status" are derived from
   `host_last_seen_at` freshness — not the file's own mtime, which the tray's
   writes would keep fresh while the host is gone. Access state is derived
   from the tray's probe timestamp. Staleness is judged per component, never
   per file.

## Options considered

### Stack

| Option | Verdict | One-line reason |
|---|---|---|
| Rust tray app | **Accepted** | One language and toolchain; reuses `otp-core` types (per-source access checks are new code — `otp-readers` has no probes today); keeps the system small per design §8. |
| SwiftUI app | Rejected | A second language and toolchain (Xcode/Swift) duplicating status logic for a status-only app; against "keep the system small". |

### Status transport

| Option | Verdict | One-line reason |
|---|---|---|
| Status file | **Accepted** | Simplest option: no daemon, no socket, no IPC surface; atomic rename gives readers a consistent snapshot. |
| Unix domain socket | Rejected | Requires a resident listener process — a daemon the design allows "only if needed"; adds an IPC surface and a second failure mode for no user-visible gain at this scale. |
| Native messaging | Rejected | Reaches the Chrome extension only, not a separate menu-bar app; it is the browser transport, not an app IPC channel. |

## Trade-offs

- **Rust tray crates are less polished than SwiftUI** for menu-bar behavior
  (icons, menu states). Mitigation: the app's scope is a status readout, not a
  rich UI; if tray behavior proves unstable on a given macOS version, the same
  status logic keeps working as a CLI command (the command's name is left to
  VAS-75).
- **Status file is pull-based**: the app sees status on its tick, not live. At
  this scale a few seconds of lag is acceptable; a socket would buy liveness we
  do not need.
- **A second binary crate** grows the workspace, but it is a thin consumer of
  existing crates — no duplicated status logic.

## Failure modes

- **Stale file**: staleness is judged per component. Access state goes "stale"
  when the tray's probe timestamp passes the threshold; agent/Chrome rows go
  "stopped"/"not seen" when `host_last_seen_at` passes the threshold. The
  threshold is a `config.toml` value (repo precedent: the age cap), not a
  hard-coded constant. If the file stops updating entirely, every row shows
  stale.
- **Torn reads**: a reader could see a half-written file. Writes go to a temp
  file in the same directory followed by `rename`, which is atomic on APFS; a
  reader either sees the old or the new file, never a mix. A corrupt or
  unparsable file is treated as "unknown", never guessed.
- **Concurrent writers**: each write is a **read-merge-write** under a
  **unique temp file name** (pid- or counter-suffixed): the writer reads the
  current file, overwrites only the fields it owns (access state and probe
  timestamp for the tray; retrieval metadata and `host_last_seen_at` for the
  host), writes the unique temp file, and renames. So neither writer erases
  the other's fields, two writers cannot interleave into one temp file, and
  last rename wins on contention — readers never observe a partial state.
- **Leftover temp files**: a killed or disk-full writer can leave its temp
  file behind. Writers remove their temp on write failure; readers ignore
  temp entries.
- **Tray app crash**: the status file is unaffected; restarting the app
  re-reads it. No state lives in the app.
- **Permission errors on `chat.db`/Mail**: the status writer records the failed
  access check per source (`denied`/`unavailable`); it never surfaces raw error
  text that could contain message content.

## How OTP values stay out of the status channel

- The status schema is a fixed set of fields: per-source access state (an enum
  such as `ok`/`denied`/`unavailable`), the tray's probe timestamp,
  `host_last_seen_at`, per-source retrieval *metadata* (timestamp, candidate
  count, domain name), and configured alias lists (domain names). **There is
  no field that can hold an OTP**: no code, no message body, no sender text.
- Status is derived from access checks and retrieval bookkeeping (did the query
  run, did it succeed, how many candidates), never from candidate message
  content. The writer never parses OTP codes to produce status.
- The file inherits the project's security model (design §7, OTP handling): no
  OTPs on disk, ever, in any persistent artifact. The status file is a
  persistent artifact and is held to the same rule — its schema simply has no
  place for a code.
