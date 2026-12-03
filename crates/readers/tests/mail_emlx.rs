#![forbid(unsafe_code)]

use otp_core::error::OtpError;
use otp_core::types::Source;
use otp_readers::mail;

fn well_formed_store() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/emlx/well_formed"
    )
    .to_owned()
}

fn malformed_store() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emlx/malformed").to_owned()
}

// ── well-formed file ─────────────────────────────────────────────────

#[test]
fn mail_well_formed_returns_messages() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400).unwrap();
    assert!(
        msgs.len() >= 2,
        "expected at least 2 messages, got {}",
        msgs.len()
    );
}

#[test]
fn mail_well_formed_has_correct_source() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400).unwrap();
    for m in &msgs {
        assert_eq!(m.source, Source::Mail);
    }
}

#[test]
fn mail_well_formed_extracts_senders() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400).unwrap();
    let senders: Vec<_> = msgs.iter().map(|m| m.sender.as_str()).collect();
    assert!(
        senders.contains(&"noreply@example.com"),
        "expected noreply@example.com in senders: {senders:?}"
    );
    assert!(
        senders.contains(&"otp@acme.org"),
        "expected otp@acme.org in senders: {senders:?}"
    );
}

#[test]
fn mail_well_formed_contains_bodies() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400).unwrap();
    let has_code = msgs.iter().any(|m| m.body.contains("123456"));
    assert!(has_code, "expected a message containing code 123456");
}

#[test]
fn mail_well_formed_timestamps_are_positive() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400).unwrap();
    for m in &msgs {
        assert!(m.received_at > 0, "received_at must be positive");
    }
}

// ── time-window filtering ────────────────────────────────────────────

#[test]
fn mail_short_window_returns_empty() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 3600).unwrap();
    assert!(
        msgs.is_empty(),
        "1-hour window should return no messages from fixture"
    );
}

// ── malformed file skipped ───────────────────────────────────────────

#[test]
fn mail_malformed_file_skipped() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&malformed_store(), 365 * 86400).unwrap();
    // The malformed file is skipped silently; no messages returned.
    assert!(
        msgs.is_empty(),
        "malformed files must be skipped, not crash"
    );
}

// ── unreadable store → mail_unavailable ──────────────────────────────

#[test]
fn mail_missing_store_returns_mail_unavailable() {
    let err = mail::query_mail("/nonexistent/mail/store", 3600).unwrap_err();
    assert_eq!(err, OtpError::MailUnavailable);
}

#[test]
fn mail_file_as_store_returns_mail_unavailable() {
    // A regular file (not a directory) as the store root.
    let file_path = format!(
        "{}/tests/fixtures/emlx/well_formed/V10/mailbox/INBOX.mbox/Messages/1.emlx",
        env!("CARGO_MANIFEST_DIR")
    );
    let err = mail::query_mail(&file_path, 3600).unwrap_err();
    assert_eq!(err, OtpError::MailUnavailable);
}
