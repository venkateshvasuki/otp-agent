#![forbid(unsafe_code)]

//! Error catalog for the OTP retrieval pipeline.
// Owned by VAS-50 — stubbed here so the workspace compiles.

/// Error conditions that can occur during OTP retrieval.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::InvalidDomain => "invalid_domain",
            Self::DomainNotConfigured => "domain_not_configured",
            Self::MessagesDbUnavailable => "messages_db_unavailable",
            Self::MailUnavailable => "mail_unavailable",
            Self::AccessDenied => "access_denied",
            Self::NoMatchingOtp => "no_matching_otp",
            Self::AmbiguousOtp => "ambiguous_otp",
            Self::OtpExpired => "otp_expired",
            Self::Timeout => "timeout",
        }
    }
}
