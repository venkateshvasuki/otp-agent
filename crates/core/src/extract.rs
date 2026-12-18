#![forbid(unsafe_code)]

//! Deterministic OTP extraction from message text.

use crate::config::Config;

/// A numeric OTP code extracted from a message body.
#[derive(Clone, PartialEq, Eq)]
pub struct ExtractedCode {
    /// The candidate code as a string of ASCII digits.
    pub code: String,
}

impl std::fmt::Debug for ExtractedCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtractedCode")
            .field("code", &"***")
            .finish()
    }
}

/// Extracts candidate OTP codes (4–8 digit numeric sequences) from `text`.
///
/// Returns zero or more candidates. A message must contain at least one
/// OTP keyword before any candidate is considered.  Numbers that look like
/// phone numbers, dates, currency amounts, or transaction IDs are skipped
/// (heuristic guardrails).  The caller — the matching engine — decides
/// ambiguity when multiple codes are returned.
///
/// An 8-digit run starting with `19` or `20` is treated as a YYYYMMDD date
/// and never extracted.  This false-rejects ~2% of legitimate 8-digit OTPs
/// that happen to start with those prefixes; the system fails closed.
pub fn extract_codes(text: &str, cfg: &Config) -> Vec<ExtractedCode> {
    let lower = text.to_lowercase();

    if !cfg
        .otp_keywords
        .iter()
        .any(|kw| lower.contains(kw.as_str()))
    {
        return vec![];
    }

    digit_runs(text.as_bytes())
        .filter(|&(start, end)| is_candidate(text, start, end, cfg))
        .map(|(start, end)| ExtractedCode {
            code: text[start..end].to_string(),
        })
        .collect()
}

/// Byte ranges of every maximal ASCII-digit run in `bytes`.
fn digit_runs(bytes: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let starts = std::iter::successors(
        bytes.iter().position(|b| b.is_ascii_digit()),
        move |&start| {
            let end = start
                + bytes[start..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
            bytes[end..]
                .iter()
                .position(|b| b.is_ascii_digit())
                .map(|p| end + p)
        },
    );
    starts.map(move |start| {
        let end = start
            + bytes[start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        (start, end)
    })
}

fn is_candidate(text: &str, start: usize, end: usize, cfg: &Config) -> bool {
    let len = end - start;
    if !(4..=8).contains(&len) {
        return false;
    }
    let digits = &text[start..end];
    if dates_like_yyyymmdd(digits)
        || currency_prefix(text, start, cfg)
        || is_part_of_phone_group(text, start, end)
        || is_date_pattern(text, start, end)
    {
        return false;
    }
    let ctx_start = ctx_window_start(text, start, cfg.context_window_bytes);
    let ctx_end = ceil_char_boundary(
        text,
        end.saturating_add(cfg.context_window_bytes).min(text.len()),
    );
    !non_otp_term_nearby(&text[ctx_start..ctx_end], cfg)
}

/// Returns the window-start byte offset, floored to a char boundary.
fn ctx_window_start(text: &str, start: usize, ctx_bytes: usize) -> usize {
    let raw = start.saturating_sub(ctx_bytes);
    floor_char_boundary(text, raw)
}

/// Walk backward from `pos` to a char boundary (or 0).
fn floor_char_boundary(text: &str, pos: usize) -> usize {
    (0..=pos.min(text.len()))
        .rev()
        .find(|&p| text.is_char_boundary(p))
        .unwrap_or(0)
}

/// Walk forward from `pos` to the next char boundary (or text.len()).
fn ceil_char_boundary(text: &str, pos: usize) -> usize {
    (pos.min(text.len())..=text.len())
        .find(|&p| text.is_char_boundary(p))
        .unwrap_or(text.len())
}

fn dates_like_yyyymmdd(digits: &str) -> bool {
    digits.len() == 8 && (digits.starts_with("19") || digits.starts_with("20"))
}

fn currency_prefix(text: &str, start: usize, cfg: &Config) -> bool {
    let cs = ctx_window_start(text, start, cfg.context_window_bytes);
    let before = &text[cs..start];
    cfg.currency_symbols
        .iter()
        .any(|s| before.ends_with(s.as_str()))
        || cfg.currency_codes.iter().any(|code| {
            ends_with_ascii_case_insensitive(before.trim_end().as_bytes(), code.as_bytes())
        })
}

fn non_otp_term_nearby(ctx: &str, cfg: &Config) -> bool {
    let haystack = ctx.as_bytes();
    cfg.non_otp_terms
        .iter()
        .any(|t| contains_ascii_case_insensitive(haystack, t.as_bytes()))
}

fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

fn ends_with_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len()
        && haystack[haystack.len() - needle.len()..].eq_ignore_ascii_case(needle)
}

/// Returns true when the digit span at `start..end` is connected to
/// adjacent digit groups by phone-number separators (`-` or `.`).
fn is_part_of_phone_group(text: &str, start: usize, end: usize) -> bool {
    let before = &text[..start];
    let after = &text[end..];

    if before.ends_with('-') || before.ends_with('.') {
        let pre_sep = before[..before.len() - 1].trim_end();
        if pre_sep.ends_with(|c: char| c.is_ascii_digit()) {
            return true;
        }
    }

    if after.starts_with('-') || after.starts_with('.') {
        let post_sep = after[1..].trim_start();
        if post_sep.starts_with(|c: char| c.is_ascii_digit()) {
            return true;
        }
    }

    if before.trim_end().ends_with('+') || before.trim_end().ends_with('(') {
        return true;
    }

    false
}

/// Returns true when the digit span at `start..end` is adjacent to `/` or `-`
/// and there are digits on the other side of the separator.
fn is_date_pattern(text: &str, start: usize, end: usize) -> bool {
    let b = text.as_bytes();

    if start > 1 && (b[start - 1] == b'/' || b[start - 1] == b'-') && b[start - 2].is_ascii_digit()
    {
        return true;
    }

    if end + 1 < b.len() && (b[end] == b'/' || b[end] == b'-') && b[end + 1].is_ascii_digit() {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn test_cfg() -> Config {
        Config::default()
    }

    // ── keyword detection ──

    #[test]
    fn keyword_case_insensitive() {
        let cfg = test_cfg();
        let codes = extract_codes("Your OtP is 123456", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    // ── Debug masking ──

    #[test]
    fn extracted_code_debug_masks_code() {
        let c = ExtractedCode {
            code: "123456".into(),
        };
        let dbg = format!("{:?}", c);
        assert!(!dbg.contains("123456"), "Debug leaked OTP: {dbg}");
        assert!(dbg.contains("***"), "Debug should mask code: {dbg}");
    }

    // ── length bounds ──

    #[test]
    fn rejects_3_digit() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 123", &cfg);
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn rejects_9_digit() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 123456789", &cfg);
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn extracts_8_digit_non_date() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 99123456", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "99123456");
    }

    // ── multiple codes ──

    #[test]
    fn multiple_distinct_codes_returned() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 123456 is also visible as 654321", &cfg);
        assert_eq!(codes.len(), 2);
        let vals: Vec<&str> = codes.iter().map(|c| c.code.as_str()).collect();
        assert!(vals.contains(&"123456"));
        assert!(vals.contains(&"654321"));
    }

    #[test]
    fn same_code_twice_returns_both() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 123456. Repeat: 123456", &cfg);
        assert_eq!(codes.len(), 2);
        assert_eq!(codes[0].code, "123456");
        assert_eq!(codes[1].code, "123456");
    }

    // ── phone number rejection ──

    #[test]
    fn rejects_hyphenated_phone() {
        let cfg = test_cfg();
        let codes = extract_codes("Verification code 555-123-4567", &cfg);
        assert!(codes.is_empty(), "should reject hyphenated phone groups");
    }

    #[test]
    fn rejects_parenthesized_phone() {
        let cfg = test_cfg();
        let codes = extract_codes("Your OTP: Call (555) 123-4567", &cfg);
        assert!(codes.is_empty(), "should reject parenthesized phone");
    }

    #[test]
    fn rejects_leading_plus_phone() {
        let cfg = test_cfg();
        let codes = extract_codes("Security code +1-555-123-4567", &cfg);
        assert!(codes.is_empty(), "should reject intl phone with +");
    }

    // ── date rejection ──

    #[test]
    fn code_next_to_slash_date_still_extracted() {
        let cfg = test_cfg();
        let codes = extract_codes("Your OTP code for 12/31/2024 is 123456", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn code_next_to_dash_date_still_extracted() {
        let cfg = test_cfg();
        let codes = extract_codes("Login code sent on 2024-12-31: 123456", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn rejects_yyyymmdd_date() {
        let cfg = test_cfg();
        let codes = extract_codes("Your OTP: 20241231", &cfg);
        assert!(codes.is_empty(), "should reject YYYYMMDD date");
    }

    #[test]
    fn rejects_19xx_date() {
        let cfg = test_cfg();
        let codes = extract_codes("One-time password: 19991231", &cfg);
        assert!(codes.is_empty(), "should reject 19xx date");
    }

    // ── amount rejection ──

    #[test]
    fn rejects_dollar_amount() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: $123456", &cfg);
        assert!(codes.is_empty(), "should reject dollar amount");
    }

    #[test]
    fn rejects_euro_amount() {
        let cfg = test_cfg();
        let codes = extract_codes("Passcode: €1234", &cfg);
        assert!(codes.is_empty(), "should reject euro amount");
    }

    #[test]
    fn rejects_pound_amount() {
        let cfg = test_cfg();
        let codes = extract_codes("Your security code: £5678", &cfg);
        assert!(codes.is_empty(), "should reject pound amount");
    }

    #[test]
    fn rejects_yen_amount() {
        let cfg = test_cfg();
        let codes = extract_codes("Verification code: ¥9999", &cfg);
        assert!(codes.is_empty(), "should reject yen amount");
    }

    #[test]
    fn rejects_usd_prefix() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: USD 1234", &cfg);
        assert!(codes.is_empty(), "should reject USD-prefixed number");
    }

    // ── transaction / account ID rejection ──

    #[test]
    fn rejects_transaction_id() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: Your transaction ID is 12345678", &cfg);
        assert!(codes.is_empty(), "should reject transaction ID");
    }

    #[test]
    fn rejects_reference_id() {
        let cfg = test_cfg();
        let codes = extract_codes("Security code: Reference 123456", &cfg);
        assert!(codes.is_empty(), "should reject reference number");
    }

    #[test]
    fn rejects_account_number() {
        let cfg = test_cfg();
        let codes = extract_codes("Login code: Account 78901234", &cfg);
        assert!(codes.is_empty(), "should reject account number");
    }

    #[test]
    fn rejects_order_id() {
        let cfg = test_cfg();
        let codes = extract_codes("Passcode: Order 1234", &cfg);
        assert!(codes.is_empty(), "should reject order number");
    }

    #[test]
    fn rejects_tracking_number() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: tracking 999999", &cfg);
        assert!(codes.is_empty(), "should reject tracking number");
    }

    #[test]
    fn rejects_confirmation_number() {
        let cfg = test_cfg();
        let codes = extract_codes("Verification code: confirmation 567890", &cfg);
        assert!(codes.is_empty(), "should reject confirmation number");
    }

    // ── edge cases ──

    #[test]
    fn empty_text() {
        let cfg = test_cfg();
        let codes = extract_codes("", &cfg);
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn text_with_only_keyword_no_digits() {
        let cfg = test_cfg();
        let codes = extract_codes("Your OTP is on its way", &cfg);
        assert_eq!(codes, vec![]);
    }

    #[test]
    fn keyword_in_weird_casing() {
        let cfg = test_cfg();
        let codes = extract_codes("your OTP: 123456", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn code_at_end_of_text() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP 1234", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234");
    }

    // ── multi-byte safety ──

    #[test]
    fn emoji_before_otp_no_panic() {
        let cfg = test_cfg();
        let codes = extract_codes("😀😀😀😀😀😀😀 OTP 1234", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234");
    }

    #[test]
    fn emoji_after_otp_no_panic() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: 123456 😊😊😊😊😊😊", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn turkish_i_lowercase_no_panic() {
        let cfg = test_cfg();
        let codes = extract_codes("aaaaaaaaaaaaaaaİ123456 otp", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "123456");
    }

    #[test]
    fn kelvin_sign_before_code_no_panic() {
        let cfg = test_cfg();
        let codes = extract_codes("KKKKKKKKKKKKKKKK OTP 1234", &cfg);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "1234");
    }

    #[test]
    fn invoice_near_code_rejected() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: invoice 123456", &cfg);
        assert!(codes.is_empty());
    }

    #[test]
    fn payment_near_code_rejected() {
        let cfg = test_cfg();
        let codes = extract_codes("OTP: payment 7890", &cfg);
        assert!(codes.is_empty());
    }
}
