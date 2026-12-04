#![forbid(unsafe_code)]

use otp_readers::mail_identity;

// ── From: local+domain extraction ─────────────────────────────

#[test]
fn extract_sender_domain_plain() {
    assert_eq!(
        mail_identity::extract_sender_domain("noreply@example.com").as_deref(),
        Some("example.com")
    );
}

#[test]
fn extract_sender_domain_with_display_name() {
    assert_eq!(
        mail_identity::extract_sender_domain("Acme OTP <otp@acme.org>").as_deref(),
        Some("acme.org")
    );
}

#[test]
fn extract_sender_domain_handles_missing_at() {
    assert_eq!(mail_identity::extract_sender_domain("no-at-sign"), None);
}

#[test]
fn extract_sender_domain_empty_from() {
    assert_eq!(mail_identity::extract_sender_domain(""), None);
}

#[test]
fn extract_sender_address_from_plain() {
    assert_eq!(
        mail_identity::extract_sender_address("noreply@example.com"),
        "noreply@example.com"
    );
}

#[test]
fn extract_sender_address_from_display_name() {
    assert_eq!(
        mail_identity::extract_sender_address("John <john@example.com>"),
        "john@example.com"
    );
}

#[test]
fn extract_sender_address_trims_whitespace() {
    assert_eq!(
        mail_identity::extract_sender_address("  user@x.com  "),
        "user@x.com"
    );
}

// ── duplicate Message-ID collapse ─────────────────────────────

#[test]
fn dedup_key_uses_message_id() {
    let k1 = mail_identity::make_dedup_key(Some("id@x.com"), "/a.emlx", 100);
    let k2 = mail_identity::make_dedup_key(Some("id@x.com"), "/b.emlx", 200);
    assert_eq!(k1, k2);
}

#[test]
fn dedup_key_different_id_yields_different_key() {
    let k1 = mail_identity::make_dedup_key(Some("a@x.com"), "/p.emlx", 100);
    let k2 = mail_identity::make_dedup_key(Some("b@x.com"), "/p.emlx", 100);
    assert_ne!(k1, k2);
}

// ── fallback key (path + date) ────────────────────────────────

#[test]
fn dedup_key_fallback_no_message_id() {
    let k1 = mail_identity::make_dedup_key(None, "/a.emlx", 100);
    let k2 = mail_identity::make_dedup_key(None, "/b.emlx", 100);
    assert_ne!(k1, k2, "different paths produce different fallback keys");
}

#[test]
fn dedup_key_fallback_format() {
    let key = mail_identity::make_dedup_key(None, "/p.emlx", 1700000000);
    assert_eq!(key, "/p.emlx:1700000000");
}

#[test]
fn dedup_key_fallback_different_timestamps() {
    let k1 = mail_identity::make_dedup_key(None, "/p.emlx", 100);
    let k2 = mail_identity::make_dedup_key(None, "/p.emlx", 200);
    assert_ne!(k1, k2);
}

// ── out-of-window exclusion ───────────────────────────────────

#[test]
fn in_window_at_cutoff() {
    assert!(mail_identity::is_in_window(100, 100));
}

#[test]
fn in_window_after_cutoff() {
    assert!(mail_identity::is_in_window(200, 100));
}

#[test]
fn out_of_window_before_cutoff() {
    assert!(!mail_identity::is_in_window(99, 100));
}

#[test]
fn out_of_window_zero_timestamp() {
    assert!(!mail_identity::is_in_window(0, 1700000000));
}

#[test]
fn out_of_window_far_past() {
    assert!(!mail_identity::is_in_window(-500, 0));
}
