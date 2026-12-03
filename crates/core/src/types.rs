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
#[derive(Clone)]
pub struct OtpResponse {
    pub ok: bool,
    pub code: Option<String>,
    pub source: Option<String>,
    pub message: String,
}

impl std::fmt::Debug for OtpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OtpResponse")
            .field("ok", &self.ok)
            .field("code", &self.code.as_ref().map(|_| "***"))
            .field("source", &self.source)
            .field("message", &self.message)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_masks_otp_code() {
        let resp = OtpResponse {
            ok: true,
            code: Some("123456".into()),
            source: Some("messages".into()),
            message: "ok".into(),
        };
        let debugged = format!("{:?}", resp);
        assert_eq!(
            debugged,
            "OtpResponse { ok: true, code: Some(\"***\"), source: Some(\"messages\"), message: \"ok\" }",
        );
        assert!(
            !debugged.contains("123456"),
            "Debug leaked a code: {debugged}"
        );

        let none_resp = OtpResponse {
            ok: false,
            code: None,
            source: None,
            message: "invalid_request".into(),
        };
        let none_debugged = format!("{:?}", none_resp);
        assert_eq!(
            none_debugged,
            "OtpResponse { ok: false, code: None, source: None, message: \"invalid_request\" }",
        );
    }
}
