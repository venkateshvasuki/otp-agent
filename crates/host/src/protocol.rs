#![forbid(unsafe_code)]

//! Chrome Native Messaging protocol — length-prefixed JSON on stdio.
// Owned by VAS-53 — stubbed here so the workspace compiles.

/// Reads one length-prefixed JSON message from stdin.
#[allow(dead_code)]
pub fn read_message() -> Option<String> {
    None
}

/// Writes one length-prefixed JSON message to stdout.
#[allow(dead_code)]
pub fn write_message(_json: &str) {}
