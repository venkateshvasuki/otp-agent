#![forbid(unsafe_code)]

//! Email sender identity extraction from the From: header.
// Owned by VAS-58 — stubbed here so the workspace compiles.

/// Extracts the domain from a From: address (e.g. "noreply@example.com" → "example.com").
pub fn extract_sender_domain(_from: &str) -> Option<String> {
    None
}
