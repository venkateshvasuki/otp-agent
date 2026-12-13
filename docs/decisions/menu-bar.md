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
2. **Status transport: a status file.** Status is a small JSON document at
   `~/.config/otp-agent/status.json`, written atomically (write a uniquely
   named temp file in the same directory, then rename), created with mode
   `0600`, and read by the tray app on its refresh tick.
3. **Writers and semantics.** The tray app probes source access itself on each
   refresh — read-only checks against `chat.db` and the Mail store, new code
   (no resident component is assumed). The native host records per-retrieval
   status during each Chrome-initiated retrieval. Because no resident daemon
   exists, "agent running / stopped" and "Chrome connection status" are
   **last-observed states inferred from the file's freshness**, not live
   process checks.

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

- **Stale file**: if the writer dies, the file stops updating. The status JSON
  carries a `written_at` timestamp; the app marks status "stale" beyond a fixed
  threshold instead of showing it as current.
- **Torn reads**: a reader could see a half-written file. Writes go to a temp
  file in the same directory followed by `rename`, which is atomic on APFS; a
  reader either sees the old or the new file, never a mix. A corrupt or
  unparsable file is treated as "unknown", never guessed.
- **Concurrent writers**: each write uses a **unique temp file name** (for
  example pid- or counter-suffixed), so two writers cannot interleave into one
  temp file and publish a torn snapshot; with unique names, last rename wins
  and readers never observe a partial state — contention degrades freshness,
  not correctness.
- **Tray app crash**: the status file is unaffected; restarting the app
  re-reads it. No state lives in the app.
- **Permission errors on `chat.db`/Mail**: the status writer records the failed
  access check per source (`denied`/`unavailable`); it never surfaces raw error
  text that could contain message content.

## How OTP values stay out of the status channel

- The status schema is a fixed set of fields: per-source access state (an enum
  such as `ok`/`denied`/`unavailable`), agent running state, Chrome connection
  state, per-source retrieval *metadata* (timestamp, candidate count, domain
  name), and configured alias lists (domain names). **There is no field that
  can hold an OTP**: no code, no message body, no sender text.
- Status is derived from access checks and retrieval bookkeeping (did the query
  run, did it succeed, how many candidates), never from candidate message
  content. The writer never parses OTP codes to produce status.
- The file inherits the project's security model (design §7, OTP handling): no
  OTPs on disk, ever, in any persistent artifact. The status file is a
  persistent artifact and is held to the same rule — its schema simply has no
  place for a code.
