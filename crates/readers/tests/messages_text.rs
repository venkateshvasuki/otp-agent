#![forbid(unsafe_code)]

use otp_core::error::OtpError;
use otp_core::types::Source;
use otp_readers::messages;

fn db_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/chat_text.db").to_owned()
}

/// The fixture has 9 rows: 4 recent inbound with text, 1 outbound,
/// 1 NULL text, 2 old, 2 from unusual handles.
/// With a 365-day window, we expect those 6 recent inbound native-text rows.
#[test]
fn messages_filters_inbound_only() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    for m in &msgs {
        assert!(m.body != "Thanks!", "outbound 'Thanks!' should be excluded");
    }
}

#[test]
fn messages_excludes_outbound() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let thanks = msgs.iter().find(|m| m.body == "Thanks!");
    assert!(thanks.is_none(), "outbound message must be excluded");
}

#[test]
fn messages_excludes_null_text() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let nulls = msgs.iter().filter(|m| m.body.is_empty());
    assert_eq!(nulls.count(), 0, "NULL text rows must be excluded");
}

#[test]
fn messages_time_window_filters_out_old_messages() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let old_codes = msgs
        .iter()
        .filter(|m| m.body.contains("111111") || m.body.contains("222222"));
    assert_eq!(old_codes.count(), 0, "old messages must be excluded");
}

#[test]
fn messages_short_window_returns_empty() {
    let msgs = messages::query_messages(&db_path(), 3600).unwrap();
    assert!(
        msgs.is_empty(),
        "1-hour window should return no messages from fixture"
    );
}

#[test]
fn messages_missing_db_maps_to_unavailable() {
    let err = messages::query_messages("/nonexistent/chat.db", 3600).unwrap_err();
    assert_eq!(
        err,
        OtpError::MessagesDbUnavailable,
        "missing DB must map to MessagesDbUnavailable"
    );
}

#[test]
fn messages_unreadable_db_returns_error() {
    // A directory (not a file) as DB path triggers an SQLite open error.
    let err = messages::query_messages("/", 3600).unwrap_err();
    assert!(
        err == OtpError::MessagesDbUnavailable || err == OtpError::AccessDenied,
        "unreadable path must return error"
    );
}

#[test]
fn messages_service_is_imessage_for_imessage_rows() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let imsg = msgs
        .iter()
        .find(|m| m.body == "Your code is 123456")
        .expect("imessage row with code 123456");
    assert_eq!(imsg.source, Source::Imessage);
}

#[test]
fn messages_service_is_sms_for_sms_rows() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let sms = msgs
        .iter()
        .find(|m| m.body == "OTP: 789012")
        .expect("SMS row with code 789012");
    assert_eq!(sms.source, Source::Sms);
}

#[test]
fn messages_sender_id_normalised() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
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
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    for m in &msgs {
        assert!(
            m.received_at > 0,
            "received_at must be positive Unix timestamp"
        );
    }
}

#[test]
fn messages_returns_raw_message_vec() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    assert!(!msgs.is_empty(), "should return at least one message");
    for m in &msgs {
        assert!(!m.body.is_empty(), "body must not be empty");
    }
}

#[test]
fn messages_plus_only_sender_yields_empty() {
    let msgs = messages::query_messages(&db_path(), 365 * 86400).unwrap();
    let from_plus = msgs.iter().find(|m| m.body == "Code 999888");
    if let Some(m) = from_plus {
        assert_eq!(m.sender, "");
    }
}
