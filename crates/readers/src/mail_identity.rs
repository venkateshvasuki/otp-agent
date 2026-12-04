#![forbid(unsafe_code)]

//! Email sender identity extraction, dedup key computation,
//! and time-window filtering for parsed mail.

/// Extracts the domain from a `From:` header value.
///
/// Handles plain `user@example.com` and display-name
/// `John Doe <user@example.com>` formats. Strips a trailing
/// RFC 5322 comment `(text)` before extraction. Domain is
/// lowercased. Returns `None` when no `@` is present or the
/// domain is empty.
pub fn extract_sender_domain(from: &str) -> Option<String> {
    let addr = extract_addr(from);
    let (_, domain) = addr.rsplit_once('@')?;
    let domain = strip_trailing_comment(domain);
    if domain.is_empty() {
        return None;
    }
    Some(domain.to_lowercase())
}

/// Extracts the email address from a `From:` header value.
///
/// Returns the addr-spec inside `<>` when present, otherwise the
/// trimmed value. The address is returned in original case; the
/// caller must pass it through `normalize::sender_id` to obtain a
/// canonical sender identity.
pub fn extract_sender_address(from: &str) -> String {
    extract_addr(from)
}

/// Strips display name and angle brackets, returning the addr-spec.
fn extract_addr(from: &str) -> String {
    if let Some(start) = from.find('<') {
        if let Some(end) = from[start..].find('>') {
            return from[start + 1..start + end].trim().to_string();
        }
    }
    from.trim().to_string()
}

/// Strips a trailing RFC 5322 comment `(text)` including any
/// whitespace before it. Called only on the domain portion of an
/// already-extracted address.
fn strip_trailing_comment(s: &str) -> &str {
    if let Some(pos) = s.rfind('(') {
        let before = &s[..pos];
        let trimmed = before.trim_end();
        if trimmed.is_empty() {
            s
        } else {
            trimmed
        }
    } else {
        s
    }
}

/// Builds a deduplication key for a parsed mail message.
///
/// Uses `Message-ID` when present and non-empty; falls back to
/// `path:timestamp` so distinct messages without a `Message-ID`
/// are not collapsed.
pub fn make_dedup_key(message_id: Option<&str>, path: &str, received_at: i64) -> String {
    message_id
        .filter(|id| !id.trim().is_empty())
        .map(|id| id.trim().to_string())
        .unwrap_or_else(|| format!("{}:{}", path, received_at))
}

/// Returns `true` when `received_at` is at or after the cutoff.
pub fn is_in_window(received_at: i64, cutoff: i64) -> bool {
    received_at >= cutoff
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── extract_sender_domain ──────────────────────────────────

    #[test]
    fn domain_from_plain_address() {
        assert_eq!(
            extract_sender_domain("noreply@example.com").as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn domain_from_display_name() {
        assert_eq!(
            extract_sender_domain("John Doe <john@example.com>").as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn domain_lowercased() {
        assert_eq!(
            extract_sender_domain("User@Example.COM").as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn domain_from_subdomain() {
        assert_eq!(
            extract_sender_domain("bot@mail.example.co.uk").as_deref(),
            Some("mail.example.co.uk")
        );
    }

    #[test]
    fn domain_missing_at_is_none() {
        assert_eq!(extract_sender_domain("no_at_sign"), None);
    }

    #[test]
    fn domain_empty_string_is_none() {
        assert_eq!(extract_sender_domain(""), None);
    }

    #[test]
    fn domain_trailing_at_is_none() {
        assert_eq!(extract_sender_domain("user@"), None);
    }

    #[test]
    fn domain_strips_trailing_comment() {
        assert_eq!(
            extract_sender_domain("noreply@acme.org (Acme Inc)").as_deref(),
            Some("acme.org")
        );
    }

    #[test]
    fn domain_display_name_no_brackets_with_paren() {
        assert_eq!(
            extract_sender_domain("Acme (OTP) otp@acme.org").as_deref(),
            Some("acme.org")
        );
    }

    // ── extract_sender_address ─────────────────────────────────

    #[test]
    fn address_plain() {
        assert_eq!(extract_sender_address("user@domain.com"), "user@domain.com");
    }

    #[test]
    fn address_from_display_name() {
        assert_eq!(
            extract_sender_address("Name <addr@domain.com>"),
            "addr@domain.com"
        );
    }

    #[test]
    fn address_trims_whitespace() {
        assert_eq!(
            extract_sender_address("  user@domain.com  "),
            "user@domain.com"
        );
    }

    #[test]
    fn address_bracket_with_inner_spaces() {
        assert_eq!(
            extract_sender_address("<  addr@domain.com  >"),
            "addr@domain.com"
        );
    }

    #[test]
    fn address_unclosed_bracket_returns_trimmed() {
        assert_eq!(
            extract_sender_address("John <john@example.com"),
            "John <john@example.com"
        );
    }

    #[test]
    fn address_empty_string() {
        assert_eq!(extract_sender_address(""), "");
    }

    // ── make_dedup_key ─────────────────────────────────────────

    #[test]
    fn dedup_uses_message_id() {
        assert_eq!(
            make_dedup_key(Some("<abc@x.com>"), "/p.emlx", 1700000000),
            "<abc@x.com>"
        );
    }

    #[test]
    fn dedup_fallback_path_and_timestamp() {
        assert_eq!(
            make_dedup_key(None, "/path.emlx", 1700000000),
            "/path.emlx:1700000000"
        );
    }

    #[test]
    fn dedup_same_id_same_key() {
        let k1 = make_dedup_key(Some("dup@x.com"), "/a.emlx", 100);
        let k2 = make_dedup_key(Some("dup@x.com"), "/b.emlx", 200);
        assert_eq!(k1, k2);
    }

    #[test]
    fn dedup_different_id_different_key() {
        let k1 = make_dedup_key(Some("a@x.com"), "/p.emlx", 100);
        let k2 = make_dedup_key(Some("b@x.com"), "/p.emlx", 100);
        assert_ne!(k1, k2);
    }

    #[test]
    fn dedup_fallback_different_path_different_key() {
        let k1 = make_dedup_key(None, "/a.emlx", 100);
        let k2 = make_dedup_key(None, "/b.emlx", 100);
        assert_ne!(k1, k2);
    }

    #[test]
    fn dedup_fallback_different_timestamp_different_key() {
        let k1 = make_dedup_key(None, "/p.emlx", 100);
        let k2 = make_dedup_key(None, "/p.emlx", 200);
        assert_ne!(k1, k2);
    }

    #[test]
    fn dedup_empty_message_id_falls_back() {
        let k1 = make_dedup_key(Some(""), "/a.emlx", 100);
        let k2 = make_dedup_key(Some(""), "/b.emlx", 100);
        assert_ne!(
            k1, k2,
            "empty Message-ID should fall back to path:timestamp"
        );
    }

    #[test]
    fn dedup_whitespace_message_id_falls_back() {
        let k1 = make_dedup_key(Some("   "), "/a.emlx", 100);
        let k2 = make_dedup_key(Some("   "), "/b.emlx", 100);
        assert_ne!(k1, k2);
    }

    #[test]
    fn dedup_padded_id_is_trimmed() {
        let k1 = make_dedup_key(Some(" id@x "), "/a.emlx", 100);
        let k2 = make_dedup_key(Some("id@x"), "/b.emlx", 200);
        assert_eq!(k1, k2, "padded Message-ID should be trimmed to match");
    }

    // ── is_in_window ───────────────────────────────────────────

    #[test]
    fn in_window_at_cutoff() {
        assert!(is_in_window(100, 100));
    }

    #[test]
    fn in_window_after_cutoff() {
        assert!(is_in_window(200, 100));
    }

    #[test]
    fn out_of_window_before_cutoff() {
        assert!(!is_in_window(99, 100));
    }

    #[test]
    fn out_of_window_far_past() {
        assert!(!is_in_window(0, 1700000000));
    }

    #[test]
    fn out_of_window_negative_timestamp() {
        assert!(!is_in_window(-1, 0));
    }
}
