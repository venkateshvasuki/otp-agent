#![forbid(unsafe_code)]

use chrono::Utc;
use otp_core::error::OtpError;
use otp_core::types::Source;
use otp_readers::mail;
use std::fs;

/// Default max_message_bytes used by tests — generous enough for all fixtures.
const MAX_BYTES: u64 = 1_048_576;

/// Builds a temp store with `.emlx` files whose `Date:` headers are
/// offset from `Utc::now()` by `offsets_seconds`. Each entry is an
/// `(offset_seconds, from_addr, message_id, subject, body_text)` tuple.
/// Returns the store root path.
///
/// Offset > 0 places the date in the future; offset < 0 places it in the
/// past. A 0 offset means "now".
#[allow(clippy::unwrap_used)]
fn build_temp_store(files: &[(i64, &str, &str, &str, &str)]) -> String {
    let root = std::env::temp_dir().join(format!("mail_test_{}", uuid()));
    let msgs_dir = root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now();
    for (i, (offset, from, msg_id, subject, body)) in files.iter().enumerate() {
        let ts = now.timestamp() + offset;
        let dt = chrono::DateTime::from_timestamp(ts, 0).unwrap();
        let date_str = dt.format("%a, %d %b %Y %H:%M:%S %z").to_string();
        let content = format!(
            "From: {from}\r\nDate: {date_str}\r\nSubject: {subject}\r\nMessage-ID: <{msg_id}>\r\nContent-Type: text/plain\r\n\r\n{body}\r\n"
        );
        // First line is byte count.
        let emlx = format!("{}\r\n{}", content.len(), content);
        let path = msgs_dir.join(format!("{}.emlx", i + 1));
        fs::write(&path, emlx).unwrap();
    }
    root.to_string_lossy().to_string()
}

/// Simple monotonically-increasing id for temp dir names.
fn uuid() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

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
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400, MAX_BYTES).unwrap();
    assert_eq!(
        msgs.len(),
        3,
        "expected exactly 3 messages, got {}",
        msgs.len()
    );
}

#[test]
fn mail_well_formed_has_correct_source() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400, MAX_BYTES).unwrap();
    for m in &msgs {
        assert_eq!(m.source, Source::Mail);
    }
}

#[test]
fn mail_well_formed_extracts_senders() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400, MAX_BYTES).unwrap();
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
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400, MAX_BYTES).unwrap();
    let has_code = msgs.iter().any(|m| m.body.contains("123456"));
    assert!(has_code, "expected a message containing code 123456");
}

#[test]
fn mail_well_formed_timestamps_are_positive() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&well_formed_store(), 365 * 86400, MAX_BYTES).unwrap();
    for m in &msgs {
        assert!(m.received_at > 0, "received_at must be positive");
    }
}

// ── time-window filtering (deterministic) ────────────────────────────

#[test]
fn mail_short_window_returns_empty() {
    // Messages dated 70–90 minutes in the past; 1-hour window excludes them.
    let store = build_temp_store(&[
        (-4200, "a@x.com", "id1", "S1", "body1"),
        (-5400, "b@x.com", "id2", "S2", "body2"),
    ]);
    let msgs = mail::query_mail(&store, 3600, MAX_BYTES).unwrap();
    assert!(
        msgs.is_empty(),
        "1-hour window should exclude messages older than 1 hour"
    );
}

#[test]
fn mail_long_window_finds_recent() {
    // Messages dated 30–55 minutes in the past; 365-day window includes them.
    let store = build_temp_store(&[
        (-1800, "a@x.com", "id1", "S1", "body1"),
        (-3300, "b@x.com", "id2", "S2", "body2"),
    ]);
    let msgs = mail::query_mail(&store, 365 * 86400, MAX_BYTES).unwrap();
    assert_eq!(msgs.len(), 2);
}

// ── malformed file skipped ───────────────────────────────────────────

#[test]
fn mail_malformed_file_skipped() {
    #[allow(clippy::unwrap_used)]
    let msgs = mail::query_mail(&malformed_store(), 365 * 86400, MAX_BYTES).unwrap();
    assert!(
        msgs.is_empty(),
        "malformed files must be skipped, not crash"
    );
}

// ── unreadable store → mail_unavailable ──────────────────────────────

#[test]
fn mail_unavailable_for_non_directories() {
    let cases: &[(&str, &str)] = &[
        ("/nonexistent/mail/store", "missing path"),
        (
            &format!(
                "{}/tests/fixtures/emlx/well_formed/V10/mailbox/INBOX.mbox/Messages/1.emlx",
                env!("CARGO_MANIFEST_DIR")
            ),
            "regular file as store root",
        ),
    ];
    for (path, _label) in cases {
        let err = mail::query_mail(path, 3600, MAX_BYTES).unwrap_err();
        assert_eq!(err, OtpError::MailUnavailable, "failed for {path}");
    }
}

// ── Message-ID dedup ─────────────────────────────────────────────────

#[test]
fn mail_deduplicates_by_message_id() {
    // Two files with the same Message-ID; only one message emitted.
    let store_root = std::env::temp_dir().join(format!("mail_dedup_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now().timestamp();
    for (i, msg_id) in ["dup@x.com", "dup@x.com"].iter().enumerate() {
        let dt = chrono::DateTime::from_timestamp(now - 3600, 0).unwrap();
        let date_str = dt.format("%a, %d %b %Y %H:%M:%S %z").to_string();
        let content = format!(
            "From: a@x.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <{msg_id}>\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
        );
        let emlx = format!("{}\r\n{}", content.len(), content);
        let path = msgs_dir.join(format!("{}.emlx", i + 1));
        fs::write(&path, emlx).unwrap();
    }

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 7200, MAX_BYTES).unwrap();
    assert_eq!(msgs.len(), 1, "duplicate Message-ID should be deduped");
}

// ── folded header ────────────────────────────────────────────────────

#[test]
fn mail_folded_subject_header() {
    let store_root = std::env::temp_dir().join(format!("mail_folded_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now();
    let dt = now - chrono::Duration::minutes(30);
    let date_str = dt.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    // Subject with a folded continuation line.
    let content = format!(
        "From: a@x.com\r\nDate: {date_str}\r\nSubject: Your\r\n\tverification code\r\nMessage-ID: <fold@x.com>\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
    );
    let emlx = format!("{}\r\n{}", content.len(), content);
    fs::write(msgs_dir.join("1.emlx"), emlx).unwrap();

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 3600, MAX_BYTES).unwrap();
    assert_eq!(msgs.len(), 1, "folded header message should parse");
}

// ── regression: Date-header year must not leak into body ────────────

#[test]
fn mail_date_year_not_in_body() {
    let store_root = std::env::temp_dir().join(format!("mail_noyear_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now();
    let date_str = now.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    let year_str = now.format("%Y").to_string();
    let content = format!(
        "From: bank@example.com\r\n\
         Date: {date_str}\r\n\
         Subject: Your OTP\r\n\
         Message-ID: <noyear@example.com>\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         \r\n\
         Your verification code is 987654"
    );
    let emlx = format!("{}\r\n{}", content.len(), content);
    fs::write(msgs_dir.join("1.emlx"), emlx).unwrap();

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, MAX_BYTES).unwrap();
    assert_eq!(msgs.len(), 1, "expected one message");
    let body = &msgs[0].body;

    assert!(
        body.contains("987654"),
        "body must contain the real code, got: {body}"
    );
    assert!(
        !body.contains(&year_str),
        "Date-header year {year_str} must not leak into body: {body}"
    );
    // Also ensure the full RFC 2822 date string is absent.
    assert!(
        !body.contains(&date_str),
        "full Date header line must not leak into body: {body}"
    );
}

#[test]
fn mail_missing_date_uses_mtime() {
    let store_root = std::env::temp_dir().join(format!("mail_mtime_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    // No Date: header — the parser should fall back to file mtime.
    let content = "From: a@x.com\r\nSubject: No date\r\nMessage-ID: <nodate@x.com>\r\nContent-Type: text/plain\r\n\r\nbody\r\n";
    let emlx = format!("{}\r\n{}", content.len(), content);
    let path = msgs_dir.join("1.emlx");
    fs::write(&path, emlx).unwrap();

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, MAX_BYTES).unwrap();
    assert_eq!(
        msgs.len(),
        1,
        "message without Date: should fall back to mtime"
    );
    assert!(
        msgs[0].received_at > 0,
        "mtime fallback should produce a positive timestamp"
    );
}

// ── max_message_bytes cap ────────────────────────────────────────────

#[test]
fn mail_oversized_file_skipped() {
    let store_root = std::env::temp_dir().join(format!("mail_oversized_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now();
    let date_str = now.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    // Build a message with a large body that exceeds the cap.
    let big_body = "x".repeat(200_000);
    let content = format!(
        "From: a@x.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <big@x.com>\r\nContent-Type: text/plain\r\n\r\n{big_body}\r\n"
    );
    let emlx = format!("{}\r\n{}", content.len(), content);
    fs::write(msgs_dir.join("1.emlx"), emlx).unwrap();

    // Also add a normal small message that should be found.
    let small = format!(
        "From: b@x.com\r\nDate: {date_str}\r\nSubject: S2\r\nMessage-ID: <small@x.com>\r\nContent-Type: text/plain\r\n\r\nabc\r\n"
    );
    let small_emlx = format!("{}\r\n{}", small.len(), small);
    fs::write(msgs_dir.join("2.emlx"), small_emlx).unwrap();

    // Cap at 10 KiB — the big one is ~200K, so it's skipped.
    let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, 10_240).unwrap();
    assert_eq!(
        msgs.len(),
        1,
        "only the small message should survive the cap"
    );
    assert_eq!(msgs[0].sender, "b@x.com");
}

#[test]
fn mail_file_just_under_cap_is_read() {
    let store_root = std::env::temp_dir().join(format!("mail_under_cap_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    let now = Utc::now();
    let date_str = now.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    let content = format!(
        "From: a@x.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <fit@x.com>\r\nContent-Type: text/plain\r\n\r\nhi\r\n"
    );
    let emlx = format!("{}\r\n{}", content.len(), content);
    // Set cap equal to the file size — should be included.
    let file_len = emlx.len() as u64;
    fs::write(msgs_dir.join("1.emlx"), emlx).unwrap();

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, file_len).unwrap();
    assert_eq!(msgs.len(), 1);
}

// ── symlink skip ─────────────────────────────────────────────────────

#[test]
fn mail_symlink_skipped() {
    #[allow(clippy::unwrap_used)]
    {
        let store_root = std::env::temp_dir().join(format!("mail_symlink_{}", uuid()));
        let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
        fs::create_dir_all(&msgs_dir).unwrap();

        // Create a real .emlx outside the store and symlink it into the store.
        let outside = std::env::temp_dir().join(format!("mail_outside_{}.emlx", uuid()));
        let now = Utc::now();
        let date_str = now.format("%a, %d %b %Y %H:%M:%S %z").to_string();
        let content = format!(
            "From: x@outside.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <out@x.com>\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
        );
        let emlx = format!("{}\r\n{}", content.len(), content);
        fs::write(&outside, emlx).unwrap();

        let link_path = msgs_dir.join("link.emlx");
        std::os::unix::fs::symlink(&outside, &link_path).unwrap();

        // Also add a valid .emlx directly in the store.
        let internal_content = format!(
            "From: a@x.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <in@x.com>\r\nContent-Type: text/plain\r\n\r\ncode 123\r\n"
        );
        let internal_emlx = format!("{}\r\n{}", internal_content.len(), internal_content);
        fs::write(msgs_dir.join("real.emlx"), internal_emlx).unwrap();

        let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, MAX_BYTES).unwrap();
        // Only the real file should appear; the symlink is skipped.
        assert_eq!(msgs.len(), 1, "symlink must be skipped, not followed");
        assert_eq!(msgs[0].sender, "a@x.com");

        // Clean up the external file.
        let _ = fs::remove_file(&outside);
    }
}

// ── non-regular entry skip ───────────────────────────────────────────

#[test]
fn mail_non_regular_entry_skipped() {
    let store_root = std::env::temp_dir().join(format!("mail_nonreg_{}", uuid()));
    let msgs_dir = store_root.join("V10/mailbox/INBOX.mbox/Messages");
    fs::create_dir_all(&msgs_dir).unwrap();

    // Create a FIFO named something.emlx — should be skipped.
    let fifo_path = msgs_dir.join("fifo.emlx");
    let result = std::process::Command::new("mkfifo")
        .arg(&fifo_path)
        .status();
    if result.is_err() {
        return;
    }

    // Also place a real .emlx in the store.
    let now = Utc::now();
    let date_str = now.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    let content = format!(
        "From: a@x.com\r\nDate: {date_str}\r\nSubject: S\r\nMessage-ID: <real@x.com>\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
    );
    let emlx = format!("{}\r\n{}", content.len(), content);
    fs::write(msgs_dir.join("real.emlx"), emlx).unwrap();

    let msgs = mail::query_mail(&store_root.to_string_lossy(), 365 * 86400, MAX_BYTES).unwrap();
    assert_eq!(
        msgs.len(),
        1,
        "FIFO named .emlx must be skipped; only the real file should parse"
    );

    // Clean up: remove the FIFO so cargo won't get stuck iterating it.
    let _ = fs::remove_file(&fifo_path);
}

// ── date prefilter before full body read ─────────────────────────────

#[test]
fn mail_old_message_rejected_before_body_decode() {
    // A message dated 2 days ago — the date prefilter should drop it
    // before MIME decoding runs.
    let store = build_temp_store(&[(
        -172800,
        "old@x.com",
        "old1",
        "OldMsg",
        "should never decode",
    )]);
    let msgs = mail::query_mail(&store, 3600, MAX_BYTES).unwrap();
    assert!(
        msgs.is_empty(),
        "old message must be rejected by date prefilter"
    );
}
