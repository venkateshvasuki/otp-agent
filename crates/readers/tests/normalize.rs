#![forbid(unsafe_code)]

use chrono::Datelike;
use chrono::Timelike;
use otp_readers::normalize;

// ── apple_epoch_to_utc ──────────────────────────────────────────────

#[test]
fn utc_conversion_apple_epoch_zero() {
    let dt = normalize::apple_epoch_to_utc(0).expect("zero should map to Apple epoch");
    assert_eq!(dt.year(), 2001);
    assert_eq!(dt.month(), 1);
    assert_eq!(dt.day(), 1);
    assert_eq!(dt.hour(), 0);
    assert_eq!(dt.minute(), 0);
    assert_eq!(dt.second(), 0);
}

#[test]
fn utc_conversion_seconds() {
    // 2026-12-03T00:00:00Z = Unix 1796256000
    // Apple epoch seconds = 1796256000 - 978307200 = 817948800
    let dt = normalize::apple_epoch_to_utc(817_948_800).expect("seconds");
    assert_eq!(dt.year(), 2026);
    assert_eq!(dt.month(), 12);
    assert_eq!(dt.day(), 3);
}

#[test]
fn utc_conversion_nanoseconds() {
    // Same Apple-epoch value in nanoseconds
    let dt = normalize::apple_epoch_to_utc(817_948_800_000_000_000).expect("nanos");
    assert_eq!(dt.year(), 2026);
    assert_eq!(dt.month(), 12);
    assert_eq!(dt.day(), 3);
}

#[test]
fn utc_conversion_boundary_second_above_threshold() {
    // 10_000_000_001 is above threshold → treated as nanoseconds → ~10 seconds
    let dt = normalize::apple_epoch_to_utc(10_000_000_001).expect("just above threshold nanos");
    // 10_000_000_001 ns = 10 seconds after Apple epoch
    assert_eq!(dt.year(), 2001);
    assert_eq!(dt.second(), 10);
}

#[test]
fn utc_conversion_boundary_second_at_threshold() {
    // 10_000_000_000 is at threshold → treated as seconds → far future
    let dt = normalize::apple_epoch_to_utc(10_000_000_000).expect("at threshold seconds");
    assert!(dt.year() > 2100);
}

#[test]
fn utc_conversion_negative() {
    let dt = normalize::apple_epoch_to_utc(-86_400).expect("-1 day before Apple epoch");
    assert_eq!(dt.year(), 2000);
    assert_eq!(dt.month(), 12);
    assert_eq!(dt.day(), 31);
}

#[test]
fn utc_conversion_overflow() {
    // i64::MAX nanoseconds -> ~9e9 seconds -> within UTC range.
    assert!(normalize::apple_epoch_to_utc(i64::MAX).is_some());
}

// ── sender_id ────────────────────────────────────────────────────────

#[test]
fn sender_email_lowercased() {
    assert_eq!(normalize::sender_id("User@Example.COM"), "user@example.com");
}

#[test]
fn sender_phone_us_with_plus() {
    assert_eq!(normalize::sender_id("+1 (555) 123-4567"), "+15551234567");
}

#[test]
fn sender_phone_us_no_plus() {
    assert_eq!(normalize::sender_id("555-123-4567"), "5551234567");
}

#[test]
fn sender_phone_uk() {
    assert_eq!(normalize::sender_id("+44 20 7946 0958"), "+442079460958");
}

#[test]
fn sender_email_already_lowercase() {
    assert_eq!(normalize::sender_id("hello@test.org"), "hello@test.org");
}

#[test]
fn sender_empty() {
    assert_eq!(normalize::sender_id(""), "");
}

#[test]
fn sender_whitespace_only() {
    assert_eq!(normalize::sender_id("   "), "");
}

#[test]
fn sender_plus_only() {
    assert_eq!(normalize::sender_id("+"), "");
}
