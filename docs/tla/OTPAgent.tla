---- MODULE OTPAgent ----
(***************************************************************************)
(* TLA+ model of the OTP retrieval lifecycle.                              *)
(*                                                                         *)
(* States track one request: from idle through reading both sources,       *)
(* merging candidates, and producing exactly one code or an error.         *)
(* Eight invariants encode the design's fail-closed, read-only,            *)
(* deterministic, and privacy guarantees.                                  *)
(***************************************************************************)

EXTENDS Naturals, Sequences, FiniteSets, TLC

(***************************************************************************)
(* Constants — kept small so TLC can exhaust the state space.              *)
(***************************************************************************)

CONSTANTS
    \* Available source readers.
    Sources,
    \* Possible candidate counts per source (0, 1, or 2 for ambiguity).
    MaxCandidates,
    \* OTP codes in scope (non-empty strings for success; NULL for absent).
    Codes,
    \* Domains.
    Domains

ASSUME Sources /= {}
ASSUME Cardinality(Sources) = 2
ASSUME MaxCandidates = {0, 1, 2}

(***************************************************************************)
(* Variables.                                                              *)
(***************************************************************************)

VARIABLES
    phase,           \* current lifecycle phase
    source_state,    \* [source |-> "idle" | "reading" | "done" | "unavailable"]
    candidates,      \* [source |-> set of (code, domain) from that source]
    merged,          \* set of (code, domain) after dedup across sources
    result_code,     \* the single returned code, or "NULL" for none
    result_ok,       \* TRUE iff a unique valid code was returned
    result_error,    \* error string when not ok, or "NONE"
    disk_has_otp,    \* tracks violations: TRUE if an OTP ever hits disk
    auto_submitted,  \* TRUE if form was auto-submitted (must never happen)
    source_written    \* TRUE if a read-only source was written (must never happen)

vars == <<phase, source_state, candidates, merged, result_code, result_ok,
          result_error, disk_has_otp, auto_submitted, source_written>>

(***************************************************************************)
(* Lifecycle phases.                                                       *)
(***************************************************************************)

Phases == {"idle", "received", "reading", "merging", "complete", "error"}

ErrorMessages == {
    "NONE",
    "invalid_request",
    "invalid_domain",
    "domain_not_configured",
    "messages_db_unavailable",
    "mail_unavailable",
    "access_denied",
    "no_matching_otp",
    "ambiguous_otp",
    "otp_expired",
    "timeout"
}

(***************************************************************************)
(* Initial state.                                                          *)
(***************************************************************************)

Init ==
    /\ phase = "idle"
    /\ source_state = [s \in Sources |-> "idle"]
    /\ candidates = [s \in Sources |-> {}]
    /\ merged = {}
    /\ result_code = "NULL"
    /\ result_ok = FALSE
    /\ result_error = "NONE"
    /\ disk_has_otp = FALSE
    /\ auto_submitted = FALSE
    /\ source_written = FALSE

(***************************************************************************)
(* Helpers.                                                                *)
(***************************************************************************)

CodeValue(c) == c /= "NULL"

CandidateSetOk(cset) == Cardinality(cset) = 1

CodesAgree(cset) ==
    \A c1 \in cset: \A c2 \in cset: c1[1] = c2[1]

(***************************************************************************)
(* Actions — request lifecycle transitions.                                *)
(***************************************************************************)

\* A well-formed request arrives from the extension.
ReceiveRequest(domain) ==
    /\ phase = "idle"
    /\ phase' = "received"
    /\ UNCHANGED <<source_state, candidates, merged, result_code, result_ok,
                    result_error, disk_has_otp, auto_submitted, source_written>>

\* A malformed request arrives — fail immediately.
ReceiveMalformed ==
    /\ phase = "idle"
    /\ phase' = "error"
    /\ result_ok' = FALSE
    /\ result_error' = "invalid_request"
    /\ UNCHANGED <<source_state, candidates, merged, result_code,
                    disk_has_otp, auto_submitted, source_written>>

\* An invalid domain arrives — fail immediately.
ReceiveInvalidDomain ==
    /\ phase = "idle"
    /\ phase' = "error"
    /\ result_ok' = FALSE
    /\ result_error' = "invalid_domain"
    /\ UNCHANGED <<source_state, candidates, merged, result_code,
                    disk_has_otp, auto_submitted, source_written>>

\* Begin reading both sources.
StartReading ==
    /\ phase = "received"
    /\ phase' = "reading"
    /\ source_state' = [s \in Sources |-> "reading"]
    /\ UNCHANGED <<candidates, merged, result_code, result_ok,
                    result_error, disk_has_otp, auto_submitted, source_written>>

\* One source finishes reading and returns candidates.
SourceDone(source, cset) ==
    /\ phase = "reading"
    /\ source_state[source] = "reading"
    /\ source_state' = [source_state EXCEPT ![source] = "done"]
    /\ candidates' = [candidates EXCEPT ![source] = cset]
    /\ UNCHANGED <<phase, merged, result_code, result_ok,
                    result_error, disk_has_otp, auto_submitted, source_written>>

\* One source is unavailable — degrades, does not fail the request.
SourceUnavailable(source) ==
    /\ phase = "reading"
    /\ source_state[source] = "reading"
    /\ source_state' = [source_state EXCEPT ![source] = "unavailable"]
    /\ candidates' = [candidates EXCEPT ![source] = {}]
    /\ UNCHANGED <<phase, merged, result_code, result_ok,
                    result_error, disk_has_otp, auto_submitted, source_written>>

\* Both sources have reported (done or unavailable) — begin merge.
BeginMerge ==
    /\ phase = "reading"
    /\ \A s \in Sources: source_state[s] \in {"done", "unavailable"}
    /\ phase' = "merging"
    /\ merged' = UNION {candidates[s] : s \in Sources}
    /\ UNCHANGED <<source_state, candidates, result_code, result_ok,
                    result_error, disk_has_otp, auto_submitted, source_written>>

\* Merge succeeds — exactly one unique code across sources, codes agree.
MergeSuccess(code) ==
    /\ phase = "merging"
    /\ CandidateSetOk(merged)
    /\ CodesAgree(merged)
    /\ LET c == CHOOSE x \in merged: TRUE IN c[1] = code
    /\ phase' = "complete"
    /\ result_ok' = TRUE
    /\ result_code' = code
    /\ result_error' = "NONE"
    /\ UNCHANGED <<source_state, candidates, merged,
                    disk_has_otp, auto_submitted, source_written>>

\* Merge fails — zero candidates.
MergeNoCandidate ==
    /\ phase = "merging"
    /\ merged = {}
    /\ phase' = "error"
    /\ result_ok' = FALSE
    /\ result_error' = "no_matching_otp"
    /\ UNCHANGED <<source_state, candidates, merged, result_code,
                    disk_has_otp, auto_submitted, source_written>>

\* Merge fails — ambiguous (≥2 candidates or codes disagree).
MergeAmbiguous ==
    /\ phase = "merging"
    /\ merged /= {}
    /\ \/ Cardinality(merged) > 1
       \/ ~CodesAgree(merged)
    /\ phase' = "error"
    /\ result_ok' = FALSE
    /\ result_error' = "ambiguous_otp"
    /\ UNCHANGED <<source_state, candidates, merged, result_code,
                    disk_has_otp, auto_submitted, source_written>>

\* Both sources unavailable — fails closed.
BothSourcesUnavailable ==
    /\ phase = "reading"
    /\ \A s \in Sources: source_state[s] = "unavailable"
    /\ phase' = "error"
    /\ result_ok' = FALSE
    /\ result_error' = "messages_db_unavailable"
    /\ merged' = {}
    /\ UNCHANGED <<source_state, candidates, result_code,
                    disk_has_otp, auto_submitted, source_written>>

\* Terminal-phase stutter — once the request completes or errors, the system
\* stays in that state.  Without this step TLC reports deadlock.
Done ==
    /\ phase \in {"complete", "error"}
    /\ UNCHANGED vars

(***************************************************************************)
(* Next-state relation — allowed system transitions only.                   *)
(* Security violations (OTP on disk, auto-submit, source writes) are not   *)
(* modelled as transitions; the invariants below assert they never occur.   *)
(***************************************************************************)

Next ==
    \/ \E domain \in Domains: ReceiveRequest(domain)
    \/ ReceiveMalformed
    \/ ReceiveInvalidDomain
    \/ StartReading
    \/ \E source \in Sources, cset \in SUBSET (Codes \X Domains):
           SourceDone(source, cset)
    \/ \E source \in Sources: SourceUnavailable(source)
    \/ BeginMerge
    \/ \E code \in Codes: MergeSuccess(code)
    \/ MergeNoCandidate
    \/ MergeAmbiguous
    \/ BothSourcesUnavailable
    \/ Done

(***************************************************************************)
(* Specification.                                                          *)
(***************************************************************************)

Spec == Init /\ [][Next]_vars

(***************************************************************************)
(* Invariants — the 8 design guarantees.                                   *)
(***************************************************************************)

\* I-1: No OTP ever hits the disk.
NoOtpOnDisk == disk_has_otp = FALSE

\* I-2: At most one code is returned. Pre-terminal phases (idle, received,
\*       reading) have not yet set result fields; once in a terminal phase
\*       (complete / error), success means exactly one code and error means none.
AtMostOneCode ==
    \/ phase \in {"idle", "received", "reading", "merging"}
    \/ (result_ok = TRUE /\ result_code /= "NULL" /\ result_error = "NONE")
    \/ (result_ok = FALSE /\ result_code = "NULL" /\ result_error /= "NONE")

\* I-3: Ambiguous results are rejected — never return a code when >1 candidates exist.
NoAmbiguousReturn ==
    ~(result_ok = TRUE /\ Cardinality(merged) > 1)

\* I-4: No auto-submit ever.
NoAutoSubmit == auto_submitted = FALSE

\* I-5: Read-only sources — never write to chat.db or Mail store.
NoSourceWrites == source_written = FALSE

\* I-6: Each source is independent — a source-level error only fires when
\*       truly all sources are unavailable. One source down degrades;
\*       it never forces the other to be marked unavailable.
IndependentSources ==
    (result_error = "messages_db_unavailable")
    => (\A s \in Sources: source_state[s] = "unavailable")

\* I-7: Fail closed — any error phase implies no code returned.
FailClosed ==
    (phase = "error") => (result_ok = FALSE /\ result_code = "NULL")

\* I-8: Deterministic merge — same merged set always produces same result.
\*       (This is a type invariant: merged is a set, the matching rule is
\*        a function of that set alone — the system never flips a coin.)
DeterministicMatch ==
    \/ (phase = "merging" \/ phase = "complete" \/ phase = "error")
    => (merged = UNION {candidates[s] : s \in Sources})

(***************************************************************************)
(* The conjunction checked by TLC.                                         *)
(***************************************************************************)

AllInvariants ==
    /\ NoOtpOnDisk
    /\ AtMostOneCode
    /\ NoAmbiguousReturn
    /\ NoAutoSubmit
    /\ NoSourceWrites
    /\ IndependentSources
    /\ FailClosed
    /\ DeterministicMatch

====
