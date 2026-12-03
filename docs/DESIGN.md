# macOS OTP Agent — Technical Design and Architecture

**Version:** 1.0 (design draft for initial release)
**Scope:** Local-first OTP retrieval and autofill for macOS via Apple Messages (iMessage/SMS). Gmail support is deferred to a later phase.

---

## 1. Project Objective

Build a **local-first OTP retrieval and autofill agent** for macOS.

The agent runs alongside Google Chrome. When a user visits a website and reaches an OTP verification step, the agent must:

1. Detect the OTP input field.
2. Identify the active website and its domain.
3. Retrieve the latest relevant OTP from Apple Messages.
4. Validate that the OTP belongs to the active website.
5. Fill the OTP field automatically.
6. Leave final form submission to the user.

**Initial release sources:** iMessage and SMS via the macOS Messages application.
**Deferred sources:** Gmail (Phase 4).

**Non-goals:** automatic form submission, general-purpose browser automation, cloud coordination, exposure of message history to any component beyond what is needed for OTP extraction.

---

## 2. Core Design Principles

| Principle | Meaning in this system |
|---|---|
| **Local-first** | All OTP processing happens on the Mac. No messages, OTPs, or authentication data leave the machine. |
| **Minimal permissions** | The agent retrieves only the information needed to identify an OTP. The browser extension and any coding agent never see the full message history. |
| **Deterministic processing** | No LLM for OTP extraction. Deterministic parsing only: regex, sender matching, timestamps, domain matching, validation rules. An LLM adds latency and attack surface for zero benefit here. |
| **Least privilege** | Each component has one responsibility. The extension detects fields and fills them; the Rust service reads Messages and extracts OTPs. Neither accesses the other's data. |
| **Fail closed** | If the agent cannot confidently identify **exactly one** valid OTP, it fills nothing. It never guesses between multiple codes. |

---

## 3. Architecture

Four logical components:

```
┌─────────────────────┐   Native Messaging    ┌─────────────────────┐
│  Chrome Extension   │ ───(length-prefixed  ─▶│  Rust Native Host   │
│  (MV3, isolated     │    JSON on stdio)     │  (single binary)    │
│   world)            │◀───────────────────── │                     │
└─────────────────────┘                       └─────────┬───────────┘
                                                        │ read-only SQLite
                                                        ▼
                                              ┌─────────────────────┐
                                              │  Messages Reader    │
                                              │  chat.db (SQLite,   │
                                              │  read-only)         │
                                              └─────────┬───────────┘
                                                        │ minimal rows
                                                        ▼
                                              ┌─────────────────────┐
                                              │  OTP Extraction &   │
                                              │  Matching Engine    │
                                              │  (deterministic)    │
                                              └─────────────────────┘
```

### A. Chrome Extension

**Technology:** Chrome Extension Manifest V3.

**Responsibilities:**

- Detect OTP input fields (static and dynamically rendered).
- Identify the current hostname.
- Request an OTP from the local native host.
- Fill the matching input field.
- Support React, Vue, and standard HTML inputs.
- Handle split (per-character) OTP inputs in a future iteration.

**Constraints:**

- Must **not** access Messages or Gmail directly.
- Must communicate with the Rust service **only** via Chrome Native Messaging.
- Must **not** rely on a localhost HTTP server (none is exposed).

### B. Rust Native Host

**Technology:** Rust.

**Responsibilities:**

- Receive requests from Chrome.
- Validate request structure and hostname.
- Query the Messages database (read-only).
- Extract candidate OTPs.
- Apply freshness and domain-matching rules.
- Return exactly one matching OTP, or a structured error.

**Protocol:** stdin/stdout with the Chrome Native Messaging length-prefixed JSON framing (4-byte little-endian length prefix followed by UTF-8 JSON).

**Constraints:**

- Must **not** log OTP values or full message contents.
- Must validate and bound all request parameters before touching the database.

### C. Messages Reader

**Source:** `~/Library/Messages/chat.db`, opened in **SQLite read-only mode**.

**Primary tables:**

- `message`
- `handle`

**Query shape:** a bounded query against recent inbound messages (LIMIT + time window), never an open-ended scan.

> **Critical implementation detail.** Modern Messages databases may store message
> content in `attributedBody` (a typedstream-encoded blob) instead of the `text`
> column. The reader **must support both formats** and must not assume every
> message has a populated `text` column.

**Reader contract:**

- Read inbound messages only; ignore outgoing (`is_from_me != 0`).
- Ignore messages outside the configured time window.
- Extract sender information (`handle.uncanonicalized_id` / service), timestamps (`date`, Apple epoch nanoseconds → normalized UTC).
- Decode plain-text content (`text`) and attributed-body content (`attributedBody`).
- Return only the minimum data required by the OTP extractor: sender, timestamp, decoded text.
- If a message cannot be decoded safely, **skip it** — never fail the whole query.

**Schema caution:** the chat.db schema varies across macOS versions. Inspect the actual schema at startup and test against representative database fixtures; do not hard-code column assumptions beyond the documented core.

### D. OTP Extraction and Matching Engine

Deterministic rules only. An OTP candidate must satisfy **all** of:

1. The message is recent (within the requested `max_age_seconds`).
2. The message is inbound.
3. The message contains OTP-related context (keyword or explicit "code" phrasing).
4. The message contains a valid numeric code (4–8 digits).
5. The sender or message content matches the requested website.
6. There is **exactly one** unambiguous candidate.

**Supported OTP lengths:** 4, 5, 6, 7, 8 digits.

**Supported keywords:**

- `OTP`
- `Verification code`
- `Security code`
- `Login code`
- `Authentication code`
- `One-time password`
- `Passcode`

**Extraction guardrails:**

- Avoid extracting unrelated numbers: phone numbers, dates, transaction IDs, account numbers, currency amounts.
- If multiple codes appear in a single message, do **not** guess — treat as ambiguous and fail closed.

---

## 4. Domain Matching Strategy

This is the highest-risk area for false fills, so it is deliberately strict.

**Configuration:** a user-editable domain registry mapping hostnames to known sender/brand aliases:

```json
{
  "domains": {
    "accounts.example.com": [
      "Example",
      "EXAMPLE"
    ],
    "login.example.org": [
      "Example Org",
      "EXORG"
    ]
  }
}
```

**Matching rules:**

1. Obtain the hostname from the active browser tab (top-level frame).
2. Normalize the hostname (lowercase, strip trailing dot, drop port).
3. Check for an exact domain match in the configuration.
4. Match configured sender or message aliases against the message sender/content.
5. Reject unrelated messages.
6. **Never** use broad aliases such as `code`, `login`, or `verify`.

**Additional constraints:**

- Do not assume a website's brand name equals its SMS sender ID.
- **Never** use the page title or arbitrary page text as the sole source of domain identity.
- For the initial release, **require an explicit domain-to-sender association** whenever the sender does not itself contain the website domain.

---

## 5. OTP Retrieval API

Simple request–response protocol over Native Messaging.

**Request:**

```json
{
  "action": "get_otp",
  "domain": "accounts.example.com",
  "max_age_seconds": 180,
  "wait_seconds": 90
}
```

**Successful response:**

```json
{
  "ok": true,
  "code": "123456",
  "source": "imessage",
  "message": "One matching recent code found"
}
```

**Unsuccessful response:**

```json
{
  "ok": false,
  "code": null,
  "source": "imessage",
  "message": "No unique matching OTP found"
}
```

**Requirements:**

- Validate all request parameters.
- Cap maximum wait time and maximum OTP age (server-side limits in the host, regardless of what the extension requests).
- Return structured errors (see error catalog below).
- Never return message contents — only the extracted code.
- Never persist OTPs; never include OTPs in logs.

### Error catalog

| Condition | Response shape |
|---|---|
| Malformed request / unknown action | `ok:false`, `message:"invalid_request"` |
| Non-HTTP(S) or unconfigurable domain | `ok:false`, `message:"invalid_domain"` |
| Domain not in registry and no self-identifying sender | `ok:false`, `message:"domain_not_configured"` |
| DB missing or unreadable | `ok:false`, `message:"messages_db_unavailable"` |
| Permission denied | `ok:false`, `message:"access_denied"` |
| No candidate at all | `ok:false`, `message:"no_matching_otp"` |
| ≥2 plausible candidates | `ok:false`, `message:"ambiguous_otp"` |
| Only expired candidates | `ok:false`, `message:"otp_expired"` |
| Wait window elapsed with no unique match | `ok:false`, `message:"timeout"` |

---

## 6. Browser Autofill Behaviour

**Field detection uses:**

- `autocomplete="one-time-code"`
- Input names, input IDs, placeholder text
- Accessible labels
- Relevant input attributes

**Dynamic forms:** a `MutationObserver` watches for OTP fields rendered after page load (React/Vue portals, delayed forms).

**When an OTP field is detected:**

1. Obtain the active hostname (top-level frame).
2. Request an OTP from the native host.
3. Wait for the response.
4. Validate the returned code.
5. Fill the input.
6. Dispatch the appropriate `input` and `change` events (so React/Vue controlled inputs see the value).
7. **Do not submit the form.**

**Behavioural rules:**

- Do **not** overwrite an input the user has already populated.
- Do **not** issue a new OTP request on every DOM mutation — use a cooldown and track the current in-flight request.
- If the user navigates to another domain, cancel or invalidate the previous request.
- Fill only same-origin (or explicitly validated) frames; do not fill cross-origin frames by default.

---

## 7. Security Model

### Messages database

- Open SQLite in **read-only mode**; never modify chat.db.
- Never copy the database file elsewhere.
- Query only recent inbound messages (bounded).
- Never expose the database to Chrome or to any debug interface.

### OTP handling

- No OTPs on disk, ever.
- No OTPs in logs, ever.
- No OTPs exposed through debugging interfaces.
- OTPs live in memory only for the duration of a single request.
- Reject expired codes; reject ambiguous results.

### Browser

- Native Messaging only; **no network-accessible API** on localhost.
- Native host manifest restricted to the installed extension ID.
- Fill OTP fields only; never auto-submit login forms.

### Website validation

- Accept only `http://` and `https://` pages.
- Validate the hostname before requesting an OTP.
- Never substitute an iframe's hostname for the top-level domain without explicit validation.
- Do not fill OTPs into cross-origin frames by default.

### macOS permissions

- Reading `~/Library/Messages/chat.db` may require **Full Disk Access** for the host binary (or its parent app/terminal context).
- Document the required permission setup in the README; provide a menu-bar status indicator (Phase 5).
- Never disable SIP or reduce macOS security settings to make this work.

---

## 8. Technology Decisions

| Component | Technology | Reason |
|---|---|---|
| Core service | Rust | Memory safety, low resource usage, single static binary |
| Database | SQLite (read-only) | Native Messages storage |
| Browser | Chrome MV3 | Browser integration with least-privilege extension model |
| Communication | Native Messaging | No exposed localhost server |
| OTP extraction | Regex + deterministic rules | No LLM dependency; fast, auditable, offline |
| Background execution | macOS LaunchAgent (only if needed) | Persistent local service |

**Explicitly excluded:** LangChain, LangGraph, Python runtime, cloud infrastructure, remote databases, external LLM APIs, a general-purpose browser agent.

**Guiding constraint:** keep the system small.

---

## 9. Implementation Roadmap

### Phase 1 — Reliable iMessage Retrieval

- Read-only SQLite access to chat.db.
- `text` extraction.
- `attributedBody` extraction (typedstream decoding).
- Sender identification.
- Timestamp normalization (Apple epoch → UTC).
- OTP keyword detection.
- Numeric code extraction (4–8 digits).
- Domain and sender matching against the registry.
- Unit tests using synthetic messages/fixtures.
- **A CLI command for testing OTP retrieval, independent of Chrome.**

### Phase 2 — Chrome Integration

- Native Messaging host + manifest (extension-ID-pinned).
- Chrome extension: OTP field detection, domain extraction, automatic OTP requests, autofill with React/Vue event synthesis, dynamic form support, error handling.
- Test against standard-HTML and React-controlled OTP forms.

### Phase 3 — Reliability

- Duplicate message handling (same code sent twice).
- Multiple-candidate disambiguation (or safe rejection).
- Expired OTP rejection.
- Request cancellation on navigation.
- Retry/backoff handling.
- Better sender configuration UX.
- Split OTP input support (one digit per box).
- Improved attributed-body decoding coverage.

### Phase 4 — Gmail

- Second source reader using Gmail API with **read-only OAuth** scope.
- The Gmail reader follows the same domain-matching, freshness, ambiguity, and privacy rules as the Messages reader.
- Source readers stay independent behind a common trait/interface.

### Phase 5 — macOS Menu-Bar UI

Small menu-bar application showing:

- Agent running / stopped
- Messages access status
- Gmail access status
- Chrome connection status
- Configured domain aliases
- Recent retrieval status

**Never display OTPs in the activity history.**

---

## 10. Testing Requirements

Unit and integration tests (synthetic data only — **never real OTPs in fixtures**) for:

| # | Case |
|---|---|
| 1 | Valid six-digit OTP |
| 2 | Four-digit OTP |
| 3 | Eight-digit OTP |
| 4 | OTP with surrounding text |
| 5 | Message without OTP context |
| 6 | Message with multiple numeric codes |
| 7 | Expired OTP |
| 8 | Future timestamp |
| 9 | Outgoing message |
| 10 | Unrelated sender |
| 11 | Domain mismatch |
| 12 | Configured sender alias |
| 13 | Duplicate messages |
| 14 | Empty message body |
| 15 | Malformed attributed body |
| 16 | Multiple matching OTP messages |
| 17 | Missing Messages database |
| 18 | Permission denied |
| 19 | Chrome Native Messaging errors |

Additionally: representative chat.db fixtures for at least one modern macOS schema where `text` is null and content lives in `attributedBody`.

---

## 11. Acceptance Criteria

The first release is complete when:

1. The Rust service can retrieve a recent OTP from Messages.
2. It can identify the sender and timestamp.
3. It can match the OTP to a configured website.
4. It rejects ambiguous and expired codes.
5. Chrome detects an OTP field.
6. Chrome requests the OTP through Native Messaging.
7. Chrome fills the correct input.
8. The login form is **not** automatically submitted.
9. **No OTP is written to logs or persistent storage.**
10. The implementation works without any external service.

---

## 12. Instructions to the Coding Agent

Before implementation:

1. Inspect the repository and current code.
2. Review the existing Rust implementation.
3. Identify correctness and security issues.
4. Propose a short implementation plan.
5. Implement in small, testable steps.

**Constraints:**

- Do not rewrite working components without a clear reason.
- Do not assume the Messages database schema is identical across macOS versions — inspect the schema and test against representative database fixtures.
- Prioritize reliable message decoding and sender/domain matching over adding more features.

**Target:** a reliable, minimal, local macOS utility — not a general-purpose autonomous agent.
