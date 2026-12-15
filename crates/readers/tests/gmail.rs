#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use otp_core::config::Config;
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::Source;
use otp_readers::gmail::{self, GmailReader};

fn test_cfg() -> Config {
    Config::default()
}

// ── Mock transport ────────────────────────────────────────────────

struct MockTransport {
    pages: std::collections::HashMap<String, Result<String, OtpError>>,
}

impl gmail::GmailTransport for MockTransport {
    fn get(&self, url: &str, _bearer_token: &str) -> Result<String, OtpError> {
        self.pages
            .get(url)
            .cloned()
            .unwrap_or(Err(OtpError::AccessDenied))
    }
}

fn build_token_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gmail_test_{}_{}",
        std::process::id(),
        next_test_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_token_file(contents: &str) -> (String, std::path::PathBuf) {
    let dir = build_token_dir();
    let path = dir.join("gmail.token");
    std::fs::write(&path, contents).unwrap();
    (path.to_string_lossy().to_string(), dir)
}

fn next_test_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1_000_000);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

// ── Helpers ────────────────────────────────────────────────────────

fn now_epoch() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Format a date `offset_seconds` from now as RFC 2822.
fn rfc2822_date(offset_seconds: i64) -> String {
    let ts = now_epoch() + offset_seconds;
    let dt = chrono::DateTime::from_timestamp(ts, 0).expect("valid timestamp");
    dt.format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

/// Build a raw RFC 2822 email with a `From:` and `Date:` header,
/// then base64url-encode it for the Gmail API `raw` field.
fn build_raw_email(from: &str, date_offset_seconds: i64, body: &str) -> String {
    let date = rfc2822_date(date_offset_seconds);
    let rfc = format!(
        "From: {from}\r\nDate: {date}\r\nSubject: OTP\r\nMessage-ID: <id@{from}>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n"
    );
    base64url_encode(rfc.as_bytes())
}

fn base64url_encode(data: &[u8]) -> String {
    use std::fmt::Write;
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        let _ = write!(out, "{}", TABLE[((triple >> 18) & 0x3f) as usize] as char);
        let _ = write!(out, "{}", TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            let _ = write!(out, "{}", TABLE[((triple >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            let _ = write!(out, "{}", TABLE[(triple & 0x3f) as usize] as char);
        }
    }
    out.trim_end_matches('=').to_string()
}

fn build_get_response(id: &str, raw: &str) -> String {
    format!(r#"{{"id":"{id}","threadId":"t1","raw":"{raw}"}}"#)
}

fn cutoff() -> i64 {
    now_epoch() - 180
}

fn list_url() -> String {
    format!(
        "https://gmail.googleapis.com/gmail/v1/users/me/messages?q=after:{}&maxResults=50",
        cutoff()
    )
}

fn msg_url(id: &str) -> String {
    format!("https://gmail.googleapis.com/gmail/v1/users/me/messages/{id}?format=raw")
}

fn default_window() -> otp_core::types::TimeWindow {
    otp_core::types::TimeWindow {
        max_age_seconds: 180,
        wait_seconds: 0,
    }
}

// ── Unique match ───────────────────────────────────────────────────

#[test]
fn gmail_unique_match_returns_one_message() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let raw = build_raw_email(
        "noreply@example.com",
        -30,
        "Your verification code is 123456",
    );
    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok(r#"{"messages":[{"id":"m1"}]}"#.to_string()));
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();

    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].source, Source::Gmail);
    assert_eq!(msgs[0].sender, "noreply@example.com");
    assert!(msgs[0].body.contains("123456"));
}

// ── Ambiguity ──────────────────────────────────────────────────────

#[test]
fn gmail_multiple_messages_with_different_codes_returns_all() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let raw1 = build_raw_email("noreply@example.com", -20, "OTP: 111111");
    let raw2 = build_raw_email("noreply@example.com", -10, "OTP: 222222");
    let mut pages = std::collections::HashMap::new();
    pages.insert(
        list_url(),
        Ok(r#"{"messages":[{"id":"m1"},{"id":"m2"}]}"#.to_string()),
    );
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw1)));
    pages.insert(msg_url("m2"), Ok(build_get_response("m2", &raw2)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();

    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].source, Source::Gmail);
    assert_eq!(msgs[1].source, Source::Gmail);
}

// ── Sender pass-through (domain matching happens in engine) ─────────

#[test]
fn gmail_passes_senders_through_for_engine_filtering() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let raw = build_raw_email("no-reply@other.com", -30, "Verification code: 999999");
    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok(r#"{"messages":[{"id":"m1"}]}"#.to_string()));
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();

    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].sender, "no-reply@other.com");
}

// ── Missing token → access_denied ──────────────────────────────────

#[test]
fn gmail_missing_token_file_returns_access_denied() {
    let reader = GmailReader::new("/nonexistent/token/path".to_string(), test_cfg());
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

#[test]
fn gmail_empty_token_file_returns_access_denied() {
    let (token_path, _tdir) = build_token_file("");
    let reader = GmailReader::new(token_path, test_cfg());
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

#[test]
fn gmail_whitespace_only_token_file_returns_access_denied() {
    let (token_path, _tdir) = build_token_file("   \n  ");
    let reader = GmailReader::new(token_path, test_cfg());
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

#[test]
fn gmail_group_world_writable_token_file_returns_access_denied() {
    use std::os::unix::fs::PermissionsExt;
    let (token_path, _tdir) = build_token_file("fake-token");
    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o666)).unwrap();
    let reader = GmailReader::new(token_path, test_cfg());
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

#[test]
fn gmail_oversized_token_file_returns_access_denied() {
    let (token_path, _tdir) = build_token_file(&"a".repeat(5000));
    let reader = GmailReader::new(token_path, test_cfg());
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

// ── Transport error propagation ────────────────────────────────────

#[test]
fn gmail_transport_error_propagates_access_denied() {
    let (token_path, _tdir) = build_token_file("any-token");

    struct FailTransport;
    impl gmail::GmailTransport for FailTransport {
        fn get(&self, _url: &str, _bearer_token: &str) -> Result<String, OtpError> {
            Err(OtpError::AccessDenied)
        }
    }

    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(FailTransport));
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

// ── No messages in list ────────────────────────────────────────────

#[test]
fn gmail_empty_message_list_returns_empty_vec() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok(r#"{"messages":[]}"#.to_string()));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();
    assert!(msgs.is_empty());
}

// ── Deduplication by message ID ────────────────────────────────────

#[test]
fn gmail_deduplicates_by_message_id() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let mut pages = std::collections::HashMap::new();
    pages.insert(
        list_url(),
        Ok(r#"{"messages":[{"id":"m1"},{"id":"m1"}]}"#.to_string()),
    );
    let raw = build_raw_email("noreply@example.com", -30, "OTP: 654321");
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();
    assert_eq!(msgs.len(), 1);
}

// ── Malformed list JSON → access_denied ─────────────────────────────

#[test]
fn gmail_malformed_list_json_returns_access_denied() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok("not json".to_string()));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}

// ── Message missing raw field is skipped ────────────────────────────

#[test]
fn gmail_message_missing_raw_field_is_skipped() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let mut pages = std::collections::HashMap::new();
    pages.insert(
        list_url(),
        Ok(r#"{"messages":[{"id":"m1"},{"id":"m2"}]}"#.to_string()),
    );
    let raw = build_raw_email("a@example.com", -30, "OTP: 111222");
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));
    // m2 has no `raw` field.
    pages.insert(
        msg_url("m2"),
        Ok(r#"{"id":"m2","threadId":"t1"}"#.to_string()),
    );

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();
    assert_eq!(msgs.len(), 1, "message without raw field must be skipped");
}

// ── Folded From: header ─────────────────────────────────────────────

#[test]
fn gmail_folded_from_header() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let date = rfc2822_date(-30);
    let rfc = format!(
        "From: Very Long\r\n\tSender <sender@example.com>\r\nDate: {date}\r\nSubject: OTP\r\nMessage-ID: <fold@x.com>\r\nContent-Type: text/plain\r\n\r\nOTP: 999000\r\n"
    );
    let raw = base64url_encode(rfc.as_bytes());
    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok(r#"{"messages":[{"id":"m1"}]}"#.to_string()));
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].sender, "sender@example.com");
    assert!(msgs[0].body.contains("999000"));
}

// ── Unparseable Date: fallback to 0 (fail-closed) ──────────────────

#[test]
fn gmail_unparseable_date_falls_back_to_zero() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let rfc = "From: a@example.com\r\nDate: Not a real date\r\nSubject: OTP\r\nMessage-ID: <baddate@x.com>\r\nContent-Type: text/plain\r\n\r\nOTP: 777444\r\n";
    let raw = base64url_encode(rfc.as_bytes());
    let mut pages = std::collections::HashMap::new();
    pages.insert(list_url(), Ok(r#"{"messages":[{"id":"m1"}]}"#.to_string()));
    pages.insert(msg_url("m1"), Ok(build_get_response("m1", &raw)));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let msgs = reader.read(&default_window()).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(
        msgs[0].received_at, 0,
        "unparseable date must fall back to 0"
    );
}

// ── All per-message GETs fail → access_denied ──────────────────────

#[test]
fn gmail_all_per_message_gets_fail_returns_access_denied() {
    let (token_path, _tdir) = build_token_file("fake-token");

    let mut pages = std::collections::HashMap::new();
    pages.insert(
        list_url(),
        Ok(r#"{"messages":[{"id":"m1"},{"id":"m2"}]}"#.to_string()),
    );
    pages.insert(msg_url("m1"), Err(OtpError::AccessDenied));
    pages.insert(msg_url("m2"), Err(OtpError::AccessDenied));

    let transport = MockTransport { pages };
    let reader = GmailReader::with_transport(token_path, test_cfg(), Box::new(transport));
    let err = reader.read(&default_window()).unwrap_err();
    assert_eq!(err, OtpError::AccessDenied);
}
