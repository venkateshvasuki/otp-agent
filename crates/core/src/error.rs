#![forbid(unsafe_code)]

//! Error catalog for the OTP retrieval pipeline.

use serde::{Deserialize, Serialize};
use strum::{Display, EnumIter, EnumString, IntoStaticStr};

/// Error conditions that can occur during OTP retrieval.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Display,
    EnumString,
    IntoStaticStr,
    EnumIter,
    Serialize,
    Deserialize,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OtpError {
    /// The request payload was missing fields or malformed.
    InvalidRequest,
    /// The domain is present but not a valid DNS hostname.
    InvalidDomain,
    /// The domain is valid but absent from the domain registry.
    DomainNotConfigured,
    /// chat.db is missing, unreadable, or failed its safety checks.
    MessagesDbUnavailable,
    /// The Mail store is missing or failed its safety checks.
    MailUnavailable,
    /// The OS denied access to a source (TCC or file permissions).
    AccessDenied,
    /// No message matched the domain and time window.
    NoMatchingOtp,
    /// More than one distinct valid code matched; fail closed, never guess.
    AmbiguousOtp,
    /// A matched code fell outside the max-age window.
    OtpExpired,
    /// The retrieval deadline passed before a code was found.
    Timeout,
}

impl OtpError {
    /// Returns the stable error message string for each variant.
    pub fn message(&self) -> &'static str {
        self.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    use strum::IntoEnumIterator;

    /// The ten error-catalog strings from DESIGN.md §5, in order of definition.
    const CATALOG: &[(&str, OtpError)] = &[
        ("invalid_request", OtpError::InvalidRequest),
        ("invalid_domain", OtpError::InvalidDomain),
        ("domain_not_configured", OtpError::DomainNotConfigured),
        ("messages_db_unavailable", OtpError::MessagesDbUnavailable),
        ("mail_unavailable", OtpError::MailUnavailable),
        ("access_denied", OtpError::AccessDenied),
        ("no_matching_otp", OtpError::NoMatchingOtp),
        ("ambiguous_otp", OtpError::AmbiguousOtp),
        ("otp_expired", OtpError::OtpExpired),
        ("timeout", OtpError::Timeout),
    ];

    #[test]
    fn enum_iter_count_matches_catalog() {
        assert_eq!(
            OtpError::iter().count(),
            CATALOG.len(),
            "OtpError variant count must equal CATALOG length"
        );
    }

    #[test]
    fn string_representations_match_catalog() {
        for &(catalog, ref variant) in CATALOG {
            assert_eq!(
                variant.to_string(),
                catalog,
                "Display string mismatch for {catalog}"
            );
            assert_eq!(
                variant.message(),
                catalog,
                "message() mismatch for {catalog}"
            );
        }
    }

    #[test]
    fn from_str_roundtrips_catalog_strings() {
        for &(catalog, ref variant) in CATALOG {
            let parsed = OtpError::from_str(catalog).unwrap();
            assert_eq!(parsed, *variant, "FromStr mismatch for {catalog}");
        }
    }

    #[test]
    fn from_str_rejects_bogus_string() {
        assert!(
            OtpError::from_str("not_an_error").is_err(),
            "FromStr should reject a bogus string"
        );
    }
}
