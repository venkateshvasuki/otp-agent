#![forbid(unsafe_code)]

//! Error catalog for the OTP retrieval pipeline.
// Owned by VAS-50 — stubbed here so the workspace compiles.

use strum::{Display, EnumString, IntoStaticStr};

/// Error conditions that can occur during OTP retrieval.
#[derive(Debug, Clone, PartialEq, Eq, Display, EnumString, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[non_exhaustive]
pub enum OtpError {
    InvalidRequest,
    InvalidDomain,
    DomainNotConfigured,
    MessagesDbUnavailable,
    MailUnavailable,
    AccessDenied,
    NoMatchingOtp,
    AmbiguousOtp,
    OtpExpired,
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
    fn display_produces_catalog_strings() {
        for &(catalog, ref variant) in CATALOG {
            assert_eq!(
                variant.to_string(),
                catalog,
                "Display string mismatch for {catalog}"
            );
        }
    }

    #[test]
    fn message_produces_catalog_strings() {
        for &(catalog, ref variant) in CATALOG {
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
            let parsed = OtpError::from_str(catalog)
                .unwrap_or_else(|e| panic!("FromStr failed for '{catalog}': {e}"));
            assert_eq!(parsed, *variant, "FromStr mismatch for {catalog}");
        }
    }

    #[test]
    fn message_eq_display_for_all_variants() {
        for (_, variant) in CATALOG {
            assert_eq!(
                variant.to_string(),
                variant.message(),
                "message() and Display disagree for {variant:?}"
            );
        }
    }

    #[test]
    fn into_static_str_matches_catalog() {
        for &(catalog, ref variant) in CATALOG {
            let s: &'static str = variant.into();
            assert_eq!(s, catalog, "IntoStaticStr mismatch for {catalog}");
        }
    }
}
