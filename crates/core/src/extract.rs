#![forbid(unsafe_code)]

//! Deterministic OTP extraction from message text.

/// A numeric OTP code extracted from a message body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExtractedCode {
    pub code: String,
}

/// OTP-related keywords that signal a message carries a verification code (case-insensitive).
const OTP_KEYWORDS: &[&str] = &[
    "otp",
    "verification code",
    "security code",
    "login code",
    "authentication code",
    "one-time password",
    "passcode",
];

/// Context words that suggest a nearby number is NOT an OTP.
const NON_OTP_TERMS: &[&str] = &[
    "transaction",
    "reference",
    "account",
    "order",
    "tracking",
    "confirmation",
    "invoice",
    "payment",
];

/// Currency symbols and codes that prefix amounts.
const CURRENCY_SYMBOLS: &[char] = &['$', '€', '£', '¥'];
const CURRENCY_CODES: &[&str] = &["usd", "eur", "gbp"];

/// Extracts candidate OTP codes (4–8 digit numeric sequences) from `text`.
///
/// Returns zero or more candidates. A message must contain at least one
/// OTP keyword before any candidate is considered.  Numbers that look like
/// phone numbers, dates, currency amounts, or transaction IDs are skipped
/// (heuristic guardrails).  The caller — the matching engine — decides
/// ambiguity when multiple codes are returned.
pub fn extract_codes(text: &str) -> Vec<ExtractedCode> {
    let lower = text.to_lowercase();

    // No OTP keyword → no codes at all.
    if !OTP_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
        return vec![];
    }

    let bytes = text.as_bytes();
    let mut codes = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }

        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }

        let len = i - start;
        if !(4..=8).contains(&len) {
            continue;
        }

        let digits = &text[start..i];

        // YYYYMMDD dates: 8-digit number starting with 19 or 20.
        if len == 8 && (digits.starts_with("19") || digits.starts_with("20")) {
            continue;
        }

        // Context window for guardrails.
        let ctx_start = start.saturating_sub(20);
        let ctx_end = (i + 20).min(text.len());
        let ctx = &lower[ctx_start..ctx_end];

        // Currency: symbol or code immediately before digits.
        let before = &lower[ctx_start..start];
        if CURRENCY_SYMBOLS.iter().any(|s| before.ends_with(*s)) {
            continue;
        }
        if CURRENCY_CODES
            .iter()
            .any(|code| before.trim_end().ends_with(code))
        {
            continue;
        }

        // Non-OTP terms nearby.
        if NON_OTP_TERMS.iter().any(|t| ctx.contains(t)) {
            continue;
        }

        // Phone number: digit groups connected by hyphens or dots.
        if is_part_of_phone_group(text, start, i) {
            continue;
        }

        // Date pattern: digit group adjacent to '/' or '-' with digits on both sides.
        if is_date_pattern(&text[ctx_start..ctx_end], start - ctx_start, i - ctx_start) {
            continue;
        }

        codes.push(ExtractedCode {
            code: digits.to_string(),
        });
    }

    codes
}

/// Returns true when the digit span at `start..end` is connected to
/// adjacent digit groups by phone-number separators (`-` or `.`).
fn is_part_of_phone_group(text: &str, start: usize, end: usize) -> bool {
    let before = &text[..start];
    let after = &text[end..];

    // Hyphen or dot immediately before → check for digits before the separator.
    if before.ends_with('-') || before.ends_with('.') {
        let pre_sep = before[..before.len() - 1].trim_end();
        if pre_sep.ends_with(|c: char| c.is_ascii_digit()) {
            return true;
        }
    }

    // Hyphen or dot immediately after → check for digits after the separator.
    if after.starts_with('-') || after.starts_with('.') {
        let post_sep = after[1..].trim_start();
        if post_sep.starts_with(|c: char| c.is_ascii_digit()) {
            return true;
        }
    }

    // Leading `+` or `(` before the digit group (with possible whitespace).
    if before.trim_end().ends_with('+') || before.trim_end().ends_with('(') {
        return true;
    }

    false
}

/// Returns true when `ctx[rel_start..rel_end]` is adjacent to `/` or `-`
/// and there are digits on the other side of the separator.
fn is_date_pattern(ctx: &str, rel_start: usize, rel_end: usize) -> bool {
    let b = ctx.as_bytes();

    // Separator *before* with a digit before it.
    if rel_start > 1
        && (b[rel_start - 1] == b'/' || b[rel_start - 1] == b'-')
        && b[rel_start - 2].is_ascii_digit()
    {
        return true;
    }

    // Separator *after* with a digit after it.
    if rel_end + 1 < ctx.len()
        && (b[rel_end] == b'/' || b[rel_end] == b'-')
        && b[rel_end + 1].is_ascii_digit()
    {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── keyword detection ──

    #[test]
    fn no_keyword_no_codes() {
        assert_eq!(extract_codes("Here is 123456 for you"), vec![]);
    }

    #[test]
    fn keyword_otp() {
        let codes = extract_codes("Your OTP is 123456. Do not share it.");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn keyword_verification_code() {
        let codes = extract_codes("Verification code: 654321");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "654321");
    }

    #[test]
    fn keyword_security_code() {
        let codes = extract_codes("Security code 8888 is ready");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "8888");
    }

    #[test]
    fn keyword_login_code() {
        let codes = extract_codes("Your login code: 12345678");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "12345678");
    }

    #[test]
    fn keyword_authentication_code() {
        let codes = extract_codes("Authentication code: 99999");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "99999");
    }

    #[test]
    fn keyword_one_time_password() {
        let codes = extract_codes("One-time password is 777777");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "777777");
    }

    #[test]
    fn keyword_passcode() {
        let codes = extract_codes("Passcode: 4444");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "4444");
    }

    #[test]
    fn keyword_case_insensitive() {
        let codes = extract_codes("Your OtP is 123456");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    // ── length bounds ──

    #[test]
    fn extracts_4_digit_code() {
        let codes = extract_codes("OTP: 1234");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234");
    }

    #[test]
    fn extracts_5_digit_code() {
        let codes = extract_codes("OTP: 12345");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "12345");
    }

    #[test]
    fn extracts_6_digit_code() {
        let codes = extract_codes("OTP: 123456");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn extracts_7_digit_code() {
        let codes = extract_codes("OTP: 1234567");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234567");
    }

    #[test]
    fn extracts_8_digit_code() {
        let codes = extract_codes("OTP: 12345678");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "12345678");
    }

    #[test]
    fn rejects_3_digit() {
        let codes = extract_codes("OTP: 123");
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn rejects_9_digit() {
        let codes = extract_codes("OTP: 123456789");
        assert_eq!(codes, vec![]);
    }

    // ── multiple codes ──

    #[test]
    fn multiple_distinct_codes_returned() {
        let codes = extract_codes("OTP: 123456 is also visible as 654321");
        assert_eq!(codes.len(), 2);
        let vals: Vec<&str> = codes.iter().map(|c| c.code.as_str()).collect();
        assert!(vals.contains(&"123456"));
        assert!(vals.contains(&"654321"));
    }

    #[test]
    fn same_code_twice_returns_both() {
        let codes = extract_codes("OTP: 123456. Repeat: 123456");
        assert_eq!(codes.len(), 2);
        assert_eq!(codes[0].code, "123456");
        assert_eq!(codes[1].code, "123456");
    }

    // ── phone number rejection ──

    #[test]
    fn rejects_hyphenated_phone() {
        // "Call 555-123-4567. Your OTP is 7890." — the phone digits should not be
        // extracted even though an OTP keyword is present.
        let codes = extract_codes("Verification code 555-123-4567");
        assert!(codes.is_empty(), "should reject hyphenated phone groups");
    }

    #[test]
    fn rejects_parenthesized_phone() {
        let codes = extract_codes("Your OTP: Call (555) 123-4567");
        assert!(codes.is_empty(), "should reject parenthesized phone");
    }

    #[test]
    fn rejects_leading_plus_phone() {
        let codes = extract_codes("Security code +1-555-123-4567");
        assert!(codes.is_empty(), "should reject intl phone with +");
    }

    // ── date rejection ──

    #[test]
    fn rejects_slash_date() {
        let codes = extract_codes("Your OTP code for 12/31/2024 is 123456");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn rejects_dash_date() {
        let codes = extract_codes("Login code sent on 2024-12-31: 123456");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn rejects_yyyymmdd_date() {
        // 20241231 looks like a date, not an OTP.
        let codes = extract_codes("Your OTP: 20241231");
        assert!(codes.is_empty(), "should reject YYYYMMDD date");
    }

    #[test]
    fn rejects_19xx_date() {
        // 19991231 — a date from the past.
        let codes = extract_codes("One-time password: 19991231");
        assert!(codes.is_empty(), "should reject 19xx date");
    }

    // ── amount rejection ──

    #[test]
    fn rejects_dollar_amount() {
        let codes = extract_codes("OTP: $123456");
        assert!(codes.is_empty(), "should reject dollar amount");
    }

    #[test]
    fn rejects_euro_amount() {
        let codes = extract_codes("Passcode: €1234");
        assert!(codes.is_empty(), "should reject euro amount");
    }

    #[test]
    fn rejects_pound_amount() {
        let codes = extract_codes("Your security code: £5678");
        assert!(codes.is_empty(), "should reject pound amount");
    }

    #[test]
    fn rejects_yen_amount() {
        let codes = extract_codes("Verification code: ¥9999");
        assert!(codes.is_empty(), "should reject yen amount");
    }

    #[test]
    fn rejects_usd_prefix() {
        let codes = extract_codes("OTP: USD 1234");
        assert!(codes.is_empty(), "should reject USD-prefixed number");
    }

    // ── transaction / account ID rejection ──

    #[test]
    fn rejects_transaction_id() {
        let codes = extract_codes("OTP: Your transaction ID is 12345678");
        assert!(codes.is_empty(), "should reject transaction ID");
    }

    #[test]
    fn rejects_reference_id() {
        let codes = extract_codes("Security code: Reference 123456");
        assert!(codes.is_empty(), "should reject reference number");
    }

    #[test]
    fn rejects_account_number() {
        let codes = extract_codes("Login code: Account 78901234");
        assert!(codes.is_empty(), "should reject account number");
    }

    #[test]
    fn rejects_order_id() {
        let codes = extract_codes("Passcode: Order 1234");
        assert!(codes.is_empty(), "should reject order number");
    }

    #[test]
    fn rejects_tracking_number() {
        let codes = extract_codes("OTP: tracking 999999");
        assert!(codes.is_empty(), "should reject tracking number");
    }

    #[test]
    fn rejects_confirmation_number() {
        let codes = extract_codes("Verification code: confirmation 567890");
        assert!(codes.is_empty(), "should reject confirmation number");
    }

    // ── edge cases ──

    #[test]
    fn empty_text() {
        let codes = extract_codes("");
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn text_with_only_keyword_no_digits() {
        let codes = extract_codes("Your OTP is on its way");
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn keyword_in_weird_casing() {
        let codes = extract_codes("your OTP: 123456");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn code_at_end_of_text() {
        let codes = extract_codes("OTP 1234");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234");
    }
}
