#![forbid(unsafe_code)]

//! Request/response types for the OTP retrieval protocol.
// Owned by VAS-50 — stubbed here so the workspace compiles.

/// A request from the Chrome extension to the native host.
#[derive(Debug, Clone)]
pub struct OtpRequest {
    pub action: String,
    pub domain: String,
    pub max_age_seconds: u64,
    pub wait_seconds: u64,
    pub delivery_hint: Option<String>,
}

/// A successful response carrying exactly one OTP.
#[derive(Debug, Clone)]
pub struct OtpResponse {
    pub ok: bool,
    pub code: Option<String>,
    pub source: Option<String>,
    pub message: String,
}
