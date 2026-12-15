#![forbid(unsafe_code)]

//! Timestamp and sender normalization helpers.

use chrono::{DateTime, TimeZone, Utc};

/// Apple Core Foundation absolute reference date: 2001-01-01T00:00:00Z.
pub(crate) const APPLE_EPOCH_SECONDS: i64 = 978_307_200;

/// Nanoseconds per second.
pub(crate) const NANOS_PER_SECOND: i64 = 1_000_000_000;

/// Converts an Apple-epoch timestamp to a UTC [`DateTime`].
///
/// Detects second-vs-nanosecond magnitude:
/// values ≤ `ns_threshold` are treated as seconds,
/// values above that are treated as nanoseconds.
pub fn apple_epoch_to_utc(raw: i64, ns_threshold: i64) -> Option<DateTime<Utc>> {
    let seconds_since_apple_epoch = if raw > ns_threshold {
        raw.checked_div(NANOS_PER_SECOND)?
    } else {
        raw
    };
    let unix_seconds = APPLE_EPOCH_SECONDS.checked_add(seconds_since_apple_epoch)?;
    Utc.timestamp_opt(unix_seconds, 0).single()
}

/// Derives a stable, normalized sender identity from a raw handle string.
///
/// Handles come from `handle.uncanonicalized_id` and may include
/// phone numbers (`+15551234567`) or email addresses (`user@example.com`).
///
/// - Email: lowercases and trims.
/// - Phone: strips non-digit characters. Keeps `+` when the input starts with
///   `+` and at least one digit remains.
/// - Whitespace-only input trims to `""`.
/// - Digit-less non-email input maps to `""`.
pub fn sender_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return trimmed.to_owned();
    }
    if trimmed.contains('@') {
        return trimmed.to_lowercase();
    }
    let has_plus = trimmed.starts_with('+');
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    if has_plus && !digits.is_empty() {
        format!("+{digits}")
    } else {
        digits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use chrono::Timelike;

    const TEST_NS_THRESHOLD: i64 = 10_000_000_000;

    // ── apple_epoch_to_utc ──────────────────────────────────────────

    #[test]
    fn apple_epoch_zero_is_2001() {
        let dt = apple_epoch_to_utc(0, TEST_NS_THRESHOLD).expect("zero should map to Apple epoch");
        assert_eq!(dt.year(), 2001);
        assert_eq!(dt.month(), 1);
        assert_eq!(dt.day(), 1);
        assert_eq!(dt.hour(), 0);
        assert_eq!(dt.minute(), 0);
        assert_eq!(dt.second(), 0);
    }

    #[test]
    fn seconds_value_maps_correctly() {
        // 2024-01-01T00:00:00Z = Unix 1704067200
        // Apple epoch seconds for that = 1704067200 - 978307200 = 725760000
        let dt = apple_epoch_to_utc(725_760_000, TEST_NS_THRESHOLD).expect("seconds value");
        assert_eq!(dt.year(), 2024);
        assert_eq!(dt.month(), 1);
        assert_eq!(dt.day(), 1);
    }

    #[test]
    fn nanoseconds_value_maps_correctly() {
        // Same date as above but in nanoseconds: 725_760_000 * 1e9 = 725_760_000_000_000_000
        let dt = apple_epoch_to_utc(725_760_000_000_000_000, TEST_NS_THRESHOLD)
            .expect("nanoseconds value");
        assert_eq!(dt.year(), 2024);
        assert_eq!(dt.month(), 1);
        assert_eq!(dt.day(), 1);
    }

    #[test]
    fn near_threshold_seconds_treated_as_seconds() {
        let dt = apple_epoch_to_utc(TEST_NS_THRESHOLD, TEST_NS_THRESHOLD).expect("at threshold");
        // 2001-01-01 + 10_000_000_000 s = 2317-11-21
        assert_eq!(dt.year(), 2317);
    }

    #[test]
    fn above_threshold_treated_as_nanoseconds() {
        // 10_000_000_001 is above threshold → treated as nanoseconds → ~10 seconds
        let dt = apple_epoch_to_utc(10_000_000_001, TEST_NS_THRESHOLD)
            .expect("just above threshold nanos");
        assert_eq!(dt.year(), 2001);
        assert_eq!(dt.second(), 10);
    }

    #[test]
    fn large_value_still_works() {
        // i64::MAX nanoseconds -> ~9e9 seconds -> well within UTC range.
        assert!(apple_epoch_to_utc(i64::MAX, TEST_NS_THRESHOLD).is_some());
    }

    #[test]
    fn i64_min_overflow_is_none() {
        assert!(apple_epoch_to_utc(i64::MIN, TEST_NS_THRESHOLD).is_none());
    }

    #[test]
    fn negative_one_second_before_epoch() {
        let dt = apple_epoch_to_utc(-1, TEST_NS_THRESHOLD).expect("-1 second before Apple epoch");
        assert_eq!(dt.year(), 2000);
    }

    #[test]
    fn negative_day_before_epoch() {
        let dt = apple_epoch_to_utc(-86_400, TEST_NS_THRESHOLD).expect("-1 day before Apple epoch");
        assert_eq!(dt.year(), 2000);
        assert_eq!(dt.month(), 12);
        assert_eq!(dt.day(), 31);
    }

    // ── sender_id ────────────────────────────────────────────────────

    #[test]
    fn email_lowercased() {
        assert_eq!(sender_id("User@Example.COM"), "user@example.com");
    }

    #[test]
    fn email_already_lowercase() {
        assert_eq!(sender_id("hello@test.org"), "hello@test.org");
    }

    #[test]
    fn phone_strips_non_digits_preserves_plus() {
        assert_eq!(sender_id("+1 (555) 123-4567"), "+15551234567");
    }

    #[test]
    fn phone_without_plus() {
        assert_eq!(sender_id("5551234567"), "5551234567");
    }

    #[test]
    fn phone_without_plus_strips_dashes() {
        assert_eq!(sender_id("555-123-4567"), "5551234567");
    }

    #[test]
    fn phone_with_spaces() {
        assert_eq!(sender_id("  +44 20 7946 0958  "), "+442079460958");
    }

    #[test]
    fn empty_string() {
        assert_eq!(sender_id(""), "");
    }

    #[test]
    fn whitespace_only() {
        assert_eq!(sender_id("   "), "");
    }

    #[test]
    fn plus_only_strips_to_empty() {
        assert_eq!(sender_id("+"), "");
    }
}
