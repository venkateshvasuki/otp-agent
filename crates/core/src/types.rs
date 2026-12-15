#![forbid(unsafe_code)]

//! Shared types for the OTP retrieval protocol.

use crate::error::OtpError;
use serde::{Deserialize, Serialize};
use strum::{Display, EnumString};

/// The action a request asks the host to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Display, EnumString)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Action {
    /// Retrieve the single OTP for the request's domain.
    GetOtp,
}

/// Delivery source of an OTP message.
///
/// `ascii_case_insensitive` lets raw data like chat.db's `SMS` service
/// value parse through `FromStr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Display, EnumString)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case", ascii_case_insensitive)]
pub enum Source {
    /// Message delivered by the iMessage service (chat.db `service` = "iMessage").
    Imessage,
    /// Message delivered by the SMS service (chat.db `service` = "SMS").
    Sms,
    /// Message read from the local Apple Mail store.
    Mail,
    /// Message read from the Gmail API using the configured OAuth token.
    Gmail,
}

/// A single OTP candidate extracted from a message.
#[derive(Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The extracted code value; masked in `Debug` output.
    pub code: String,
    /// Delivery source the message came from.
    pub source: Source,
    /// Sender identifier (phone number or email address).
    pub sender: String,
    /// Unix epoch seconds.
    pub received_at: i64,
}

impl std::fmt::Debug for Candidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Candidate")
            .field("code", &"***")
            .field("source", &self.source)
            .field("sender", &self.sender)
            .field("received_at", &self.received_at)
            .finish()
    }
}

/// A raw message read from a source, before OTP extraction.
#[derive(Clone, PartialEq, Eq)]
pub struct RawMessage {
    /// Delivery source the message came from.
    pub source: Source,
    /// Sender identifier (phone number or email address).
    pub sender: String,
    /// Unix epoch seconds.
    pub received_at: i64,
    /// Full message body; masked in `Debug` output.
    pub body: String,
}

impl std::fmt::Debug for RawMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawMessage")
            .field("source", &self.source)
            .field("sender", &self.sender)
            .field("received_at", &self.received_at)
            .field("body", &"***")
            .finish()
    }
}

/// Time constraints for OTP retrieval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeWindow {
    /// Oldest message age accepted, in seconds.
    pub max_age_seconds: u64,
    /// How long to wait for a new message, in seconds.
    pub wait_seconds: u64,
}

/// A request from the Chrome extension to the native host.
///
/// Only `action` and `domain` are required: the extension sends the bare
/// shape. An omitted `max_age_seconds` falls back to the configured
/// `default_max_age_seconds` at the engine/host boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtpRequest {
    /// The requested action; only `Action::GetOtp` exists today.
    pub action: Action,
    /// Hostname to match against the domain registry.
    pub domain: String,
    /// Requested max message age, in seconds; `None` falls back to config.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
    /// How long to wait for a new message, in seconds.
    #[serde(default)]
    pub wait_seconds: u64,
}

impl OtpRequest {
    /// The effective age window: the request's value, or the configured
    /// default when the request omits one.
    pub fn resolved_max_age(&self, default_max_age_seconds: u64) -> u64 {
        self.max_age_seconds.unwrap_or(default_max_age_seconds)
    }
}

/// The outcome of an OTP retrieval — success or a structured error.
#[derive(Clone, Serialize)]
pub struct RetrievalOutcome {
    /// True when exactly one valid code was found.
    pub ok: bool,
    /// The code on success; masked in `Debug` output.
    pub code: Option<String>,
    /// The source the winning code came from.
    pub source: Option<Source>,
    /// Typed error reason; `None` on success. `message` stays the human
    /// string; callers discriminate on this field, never on `message`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<OtpError>,
    /// Human-readable catalog message.
    pub message: String,
}

impl RetrievalOutcome {
    /// A failure outcome: the typed error and its catalog message, in one
    /// place, so the ok↔error↔message invariant cannot be broken by hand.
    pub fn failure(err: OtpError) -> Self {
        Self {
            ok: false,
            code: None,
            source: None,
            error: Some(err),
            message: err.message().to_string(),
        }
    }

    /// A success outcome carrying the unique code and its source.
    pub fn success(code: String, source: Option<Source>) -> Self {
        Self {
            ok: true,
            code: Some(code),
            source,
            error: None,
            message: "One matching recent code found".to_string(),
        }
    }
}

impl std::fmt::Debug for RetrievalOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RetrievalOutcome")
            .field("ok", &self.ok)
            .field("code", &self.code.as_ref().map(|_| "***"))
            .field("source", &self.source)
            .field("error", &self.error)
            .field("message", &self.message)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_display_matches_design() {
        assert_eq!(Source::Imessage.to_string(), "imessage");
        assert_eq!(Source::Sms.to_string(), "sms");
        assert_eq!(Source::Mail.to_string(), "mail");
        assert_eq!(Source::Gmail.to_string(), "gmail");
    }

    #[test]
    fn source_serde_roundtrips() {
        let cases: &[(Source, &str)] = &[
            (Source::Imessage, "imessage"),
            (Source::Sms, "sms"),
            (Source::Mail, "mail"),
            (Source::Gmail, "gmail"),
        ];
        for &(ref variant, wire) in cases {
            let json = serde_json::to_string(variant).unwrap();
            assert_eq!(json, format!("\"{wire}\""));
            let parsed: Source = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, *variant);
        }
    }

    #[test]
    fn source_serde_rejects_unknown() {
        assert!(serde_json::from_str::<Source>("\"unknown\"").is_err());
        assert!(serde_json::from_str::<Source>("\"IMESSAGE\"").is_err());
    }

    #[test]
    fn source_from_str_is_case_insensitive() {
        // chat.db's service value is raw data ("SMS"); parsing must match it.
        let parsed: Source = "SMS".parse().unwrap();
        assert_eq!(parsed, Source::Sms);
        let parsed: Source = "imessage".parse().unwrap();
        assert_eq!(parsed, Source::Imessage);
        assert!("unknown".parse::<Source>().is_err());
    }

    #[test]
    fn action_serde_roundtrips() {
        let json = serde_json::to_string(&Action::GetOtp).unwrap();
        assert_eq!(json, "\"get_otp\"");
        let parsed: Action = serde_json::from_str("\"get_otp\"").unwrap();
        assert_eq!(parsed, Action::GetOtp);
        assert!(serde_json::from_str::<Action>("\"unknown_action\"").is_err());
    }

    #[test]
    fn action_strum_roundtrips() {
        assert_eq!(Action::GetOtp.to_string(), "get_otp");
        let parsed: Action = "get_otp".parse().unwrap();
        assert_eq!(parsed, Action::GetOtp);
        assert!("unknown_action".parse::<Action>().is_err());
    }

    #[test]
    fn candidate_debug_masks_otp() {
        let c = Candidate {
            code: "123456".into(),
            source: Source::Sms,
            sender: "+19998887766".into(),
            received_at: 1700000000,
        };
        let dbg = format!("{:?}", c);
        assert!(!dbg.contains("123456"), "Debug leaked OTP: {dbg}");
        assert!(dbg.contains("***"), "Debug should mask code: {dbg}");
        assert!(dbg.contains("Sms"), "Debug missing source: {dbg}");
    }

    #[test]
    fn raw_message_debug_masks_body() {
        let rm = RawMessage {
            source: Source::Imessage,
            sender: "+19998887766".into(),
            received_at: 1700000000,
            body: "Your code is 123456".into(),
        };
        let dbg = format!("{:?}", rm);
        assert!(!dbg.contains("123456"), "Debug leaked body: {dbg}");
        assert!(!dbg.contains("Your code"), "Debug leaked body: {dbg}");
        assert!(dbg.contains("***"), "Debug should mask body: {dbg}");
        assert!(dbg.contains("Imessage"), "Debug missing source: {dbg}");
    }

    #[test]
    fn retrieval_outcome_debug_masks_code() {
        let ok_resp = RetrievalOutcome {
            ok: true,
            code: Some("123456".into()),
            source: Some(Source::Mail),
            error: None,
            message: "One matching recent code found".into(),
        };
        let dbg = format!("{:?}", ok_resp);
        assert!(dbg.contains("ok: true"), "{dbg}");
        assert!(dbg.contains("\"***\""), "{dbg}");
        assert!(!dbg.contains("123456"), "Debug leaked OTP: {dbg}");

        let err_resp = RetrievalOutcome {
            ok: false,
            code: None,
            source: None,
            error: Some(OtpError::NoMatchingOtp),
            message: "no_matching_otp".into(),
        };
        let dbg = format!("{:?}", err_resp);
        assert!(dbg.contains("code: None"), "{dbg}");
    }

    #[test]
    fn retrieval_outcome_serializes_correctly() {
        let ok_resp = RetrievalOutcome {
            ok: true,
            code: Some("123456".into()),
            source: Some(Source::Imessage),
            error: None,
            message: "ok".into(),
        };
        let json = serde_json::to_string(&ok_resp).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["code"], "123456");
        assert_eq!(parsed["source"], "imessage");
        assert_eq!(parsed["message"], "ok");
        assert!(
            parsed.get("error").is_none(),
            "success must not carry error"
        );

        let err_resp = RetrievalOutcome {
            ok: false,
            code: None,
            source: None,
            error: Some(OtpError::InvalidRequest),
            message: "invalid_request".into(),
        };
        let json = serde_json::to_string(&err_resp).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["ok"], false);
        assert!(parsed["code"].is_null());
        assert!(parsed["source"].is_null());
        assert_eq!(parsed["message"], "invalid_request");
        // The typed error rides the wire as its catalog string.
        assert_eq!(parsed["error"], "invalid_request");
    }
}
