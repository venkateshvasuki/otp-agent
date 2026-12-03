#![forbid(unsafe_code)]

//! MIME parsing and decoding for email bodies.
// Owned by VAS-58 — stubbed here so the workspace compiles.

/// Extracts text/plain content from a MIME email, falling back to stripped text/html.
pub fn decode_body(_raw: &[u8]) -> Option<String> {
    None
}
