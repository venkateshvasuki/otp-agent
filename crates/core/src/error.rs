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
