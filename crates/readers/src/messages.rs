#![forbid(unsafe_code)]

//! Messages reader — reads chat.db (SQLite, read-only).
// Owned by VAS-51 — stubbed here so the workspace compiles.

/// Queries recent inbound iMessage/SMS messages from chat.db.
pub fn query_messages(_max_age_seconds: u64) -> Vec<String> {
    Vec::new()
}
