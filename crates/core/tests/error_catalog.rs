use otp_core::error::OtpError;
use std::str::FromStr;
use strum::IntoEnumIterator;

/// Every message string from DESIGN.md §5 must match exactly.
const CATALOG: &[&str] = &[
    "invalid_request",
    "invalid_domain",
    "domain_not_configured",
    "messages_db_unavailable",
    "mail_unavailable",
    "access_denied",
    "no_matching_otp",
    "ambiguous_otp",
    "otp_expired",
    "timeout",
];

#[test]
fn error_catalog_has_exactly_ten_entries() {
    assert_eq!(
        OtpError::iter().count(),
        10,
        "OtpError must have exactly 10 variants"
    );
}

#[test]
fn every_catalog_string_matches_design_s5() {
    for &design in CATALOG {
        let variant = OtpError::from_str(design)
            .unwrap_or_else(|e| panic!("FromStr failed for {design}: {e}"));
        assert_eq!(
            variant.to_string(),
            design,
            "Display string for {design} does not match DESIGN.md §5"
        );
        assert_eq!(
            variant.message(),
            design,
            "message() for {design} does not match DESIGN.md §5"
        );
    }
}

#[test]
fn every_variant_roundtrips_via_from_str() {
    for variant in OtpError::iter() {
        let design = variant.to_string();
        let parsed = OtpError::from_str(&design)
            .unwrap_or_else(|e| panic!("FromStr failed for {design}: {e}"));
        assert_eq!(parsed, variant, "FromStr roundtrip mismatch for {design}");
    }
}

#[test]
fn bogus_string_is_rejected() {
    assert!(
        OtpError::from_str("not_an_error").is_err(),
        "Bogus string should be rejected"
    );
}

#[test]
fn serde_serializes_using_catalog_strings() {
    for design in CATALOG {
        let variant = OtpError::from_str(design).unwrap();
        let json = serde_json::to_string(&variant)
            .unwrap_or_else(|e| panic!("Serialize failed for {design}: {e}"));
        let expected = format!("\"{design}\"");
        assert_eq!(
            json, expected,
            "Serialize string for {design} does not match DESIGN.md §5"
        );
        let deserialized: OtpError = serde_json::from_str(&json)
            .unwrap_or_else(|e| panic!("Deserialize failed for {design}: {e}"));
        assert_eq!(
            deserialized, variant,
            "Deserialize roundtrip failed for {design}"
        );
    }
}

#[test]
fn serde_rejects_unknown_error_string() {
    let result: Result<OtpError, _> = serde_json::from_str("\"not_an_error\"");
    assert!(
        result.is_err(),
        "Unknown error string must fail deserialization"
    );

    let result: Result<OtpError, _> = serde_json::from_str("\"INVALID_REQUEST\"");
    assert!(
        result.is_err(),
        "Wrong-case string must fail deserialization"
    );
}

#[test]
fn display_and_message_are_identical() {
    for variant in OtpError::iter() {
        assert_eq!(
            variant.to_string(),
            variant.message(),
            "Display and message() must be identical for {}",
            variant
        );
    }
}
