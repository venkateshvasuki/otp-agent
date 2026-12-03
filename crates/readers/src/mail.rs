#![forbid(unsafe_code)]

//! Apple Mail reader — scans .emlx files read-only.
// Owned by VAS-58 — stubbed here so the workspace compiles.

/// Scans the Mail store for recent inbound emails.
pub fn query_mail(_max_age_seconds: u64) -> Vec<String> {
    Vec::new()
}
