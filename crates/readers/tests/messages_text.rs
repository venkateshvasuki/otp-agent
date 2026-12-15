#![forbid(unsafe_code)]

use otp_core::config::Config;
use otp_core::error::OtpError;
use otp_core::types::Source;
use otp_readers::messages;

fn db_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/chat_text.db").to_owned()
}

fn schema_db_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/chat_schema.db").to_owned()
}

fn cfg() -> Config {
    Config::default()
}

/// The fixture has 12 rows: 5 recent inbound with text, 1 outbound,
/// 1 NULL text, 2 old, 2 unusual handles, plus 3 NULL/edge case rows
/// for skip-on-bad-row testing.
/// With a 365-day window, we expect 7 recent native-text rows
/// (5 original + 2 edge-case rows that resolve correctly).

#[test]
fn messages_excludes_outbound() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let thanks = msgs.iter().find(|m| m.body == "Thanks!");
    assert!(thanks.is_none(), "outbound message must be excluded");
}

#[test]
fn messages_null_text_excluded() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let nulls = msgs.iter().filter(|m| m.body.is_empty());
    assert_eq!(nulls.count(), 0, "NULL text rows must be excluded");
}

#[test]
fn messages_time_window_filters_out_old_messages() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let old_codes = msgs
        .iter()
        .filter(|m| m.body.contains("111111") || m.body.contains("222222"));
    assert_eq!(old_codes.count(), 0, "old messages must be excluded");
}

#[test]
fn messages_short_window_returns_empty() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 3600, &cfg()).unwrap();
    assert!(
        msgs.is_empty(),
        "1-hour window should return no messages from fixture"
    );
}

#[test]
fn messages_missing_db_maps_to_unavailable() {
    let err = messages::query_messages("/nonexistent/chat.db", 3600, &cfg()).unwrap_err();
    assert_eq!(
        err,
        OtpError::MessagesDbUnavailable,
        "missing DB must map to MessagesDbUnavailable"
    );
}

#[test]
fn messages_unreadable_db_returns_error() {
    // A directory (not a file) as DB path triggers an SQLite open error.
    let err = messages::query_messages("/", 3600, &cfg()).unwrap_err();
    assert!(
        err == OtpError::MessagesDbUnavailable || err == OtpError::AccessDenied,
        "unreadable path must return error"
    );
}

#[test]
fn messages_service_is_imessage_for_imessage_rows() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let imsg = msgs
        .iter()
        .find(|m| m.body == "Your code is 123456")
        .expect("imessage row with code 123456");
    assert_eq!(imsg.source, Source::Imessage);
}

#[test]
fn messages_service_is_sms_for_sms_rows() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let sms = msgs
        .iter()
        .find(|m| m.body == "OTP: 789012")
        .expect("SMS row with code 789012");
    assert_eq!(sms.source, Source::Sms);
}

#[test]
fn messages_sender_id_normalised() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let from_email = msgs
        .iter()
        .find(|m| m.body == "OTP: 789012")
        .expect("email sender row");
    assert_eq!(from_email.sender, "user@example.com");

    let from_phone = msgs
        .iter()
        .find(|m| m.body == "Code 345678 for login")
        .expect("phone sender row");
    assert_eq!(from_phone.sender, "+449999888877");
}

#[test]
fn messages_received_at_is_timestamp() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    for m in &msgs {
        assert!(
            m.received_at > 0,
            "received_at must be positive Unix timestamp"
        );
    }
}

#[test]
fn messages_returns_raw_message_vec() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    assert!(!msgs.is_empty(), "should return at least one message");
    for m in &msgs {
        assert!(!m.body.is_empty(), "body must not be empty");
    }
}

#[test]
fn messages_plus_only_sender_normalizes_empty() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let from_plus = msgs
        .iter()
        .find(|m| m.body == "Code 999888")
        .expect("plus-only sender row must be present");
    assert_eq!(from_plus.sender, "");
    assert_eq!(from_plus.source, Source::Imessage);
}

#[test]
fn messages_null_service_defaults_to_imessage() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let msg = msgs
        .iter()
        .find(|m| m.body == "Service is null test")
        .expect("NULL service row must be present and not crash");
    assert_eq!(msg.source, Source::Imessage);
    assert!(!msg.body.is_empty());
}

#[test]
fn messages_null_sender_defaults_to_empty() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let msg = msgs
        .iter()
        .find(|m| m.body == "Null sender test")
        .expect("NULL sender row must be present and not crash");
    assert_eq!(msg.sender, "");
}

#[test]
fn messages_orphan_handle_does_not_crash() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&db_path(), 365 * 86400, &cfg()).unwrap();
    let msg = msgs
        .iter()
        .find(|m| m.body == "Orphan handle test")
        .expect("orphan handle row must be present via LEFT JOIN");
    assert_eq!(msg.sender, "");
    assert_eq!(msg.source, Source::Imessage);
}

// ── schema-aware reads: attributedBody + nanosecond dates ─────────────

const RECENT_WINDOW_SECONDS: u64 = 365 * 86400;

#[test]
fn messages_decodes_attributed_body_when_text_null() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&schema_db_path(), RECENT_WINDOW_SECONDS, &cfg()).unwrap();
    let decoded = msgs
        .iter()
        .find(|m| m.body == "Your code is 123456")
        .expect("NULL-text recent row must decode from attributedBody");
    assert_eq!(decoded.source, Source::Imessage);
    assert_eq!(decoded.sender, "+15551234567");
    assert_eq!(msgs.len(), 3, "three recent rows expected");
}

#[test]
fn messages_time_window_cuts_off_old_nanosecond_rows() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&schema_db_path(), RECENT_WINDOW_SECONDS, &cfg()).unwrap();
    // The 500-day-old nanosecond row must be cut off even though its blob
    // is decodable; it must not surface as a recent message.
    assert!(
        !msgs.iter().any(|m| m.body == "OTP: 789012"),
        "old decodable nanosecond row leaked through: {msgs:?}"
    );
}

#[test]
fn messages_recent_second_unit_row_still_works() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&schema_db_path(), RECENT_WINDOW_SECONDS, &cfg()).unwrap();
    let sec = msgs
        .iter()
        .find(|m| m.body == "Recent seconds: 445566")
        .expect("recent second-unit row must be returned");
    assert_eq!(sec.source, Source::Sms);
    assert_eq!(sec.sender, "+449999888877");
}

#[test]
fn messages_malformed_attributed_body_skipped() {
    // The nil-object blob decodes to None and the row is skipped; the query
    // succeeds and every other recent row still arrives.
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&schema_db_path(), RECENT_WINDOW_SECONDS, &cfg()).unwrap();
    let bodies: Vec<&str> = msgs.iter().map(|m| m.body.as_str()).collect();
    assert!(
        bodies.contains(&"Your code is 123456"),
        "decodable row missing; bodies: {bodies:?}"
    );
    assert!(
        bodies.contains(&"Recent seconds: 445566"),
        "second-unit row missing; bodies: {bodies:?}"
    );
    assert!(
        bodies.contains(&"Text wins over blob: 999888"),
        "text-wins row missing; bodies: {bodies:?}"
    );
    assert_eq!(msgs.len(), 3, "malformed row must be skipped, not fatal");
}

#[test]
fn messages_text_wins_over_attributed_body_when_both_present() {
    #[allow(clippy::unwrap_used)]
    let msgs = messages::query_messages(&schema_db_path(), RECENT_WINDOW_SECONDS, &cfg()).unwrap();
    let both = msgs
        .iter()
        .find(|m| m.body == "Text wins over blob: 999888")
        .expect("row with both text and attributedBody must be returned");
    assert_eq!(both.source, Source::Imessage);
    assert_eq!(both.sender, "+15551234567");
    // The blob for row 7 decodes to "OTP: 789012"; text must win.
    assert!(
        !msgs.iter().any(|m| m.body == "OTP: 789012"),
        "blob body must not surface when text is present; got: {msgs:?}"
    );
}
