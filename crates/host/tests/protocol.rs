use std::io::Cursor;

use otp_core::error::OtpError;
use otp_host::protocol::{self, MAX_FRAME_SIZE};

/// Helper: encode a JSON string into a length-prefixed frame buffer.
#[allow(clippy::unwrap_used)]
fn encode_frame(json: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    protocol::write_frame(&mut buf, json).unwrap();
    buf
}

#[test]
fn round_trip_simple_json() {
    let input = r#"{"action":"get_otp","domain":"example.com"}"#;
    let encoded = encode_frame(input);
    let mut cursor = Cursor::new(&encoded[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(input.to_string()));
}

#[test]
fn round_trip_empty_object() {
    let input = "{}";
    let encoded = encode_frame(input);
    let mut cursor = Cursor::new(&encoded[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(input.to_string()));
}

#[test]
fn round_trip_unicode_chars() {
    let input = r#"{"domain":"café.com","code":"★"}"#;
    let encoded = encode_frame(input);
    let mut cursor = Cursor::new(&encoded[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(input.to_string()));
}

#[test]
fn truncated_frame_missing_body_bytes() {
    // Write a length prefix claiming 1024 bytes but provide only 10.
    let mut buf = Vec::new();
    buf.extend_from_slice(&1024u32.to_le_bytes());
    buf.extend_from_slice(b"only ten");
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn truncated_frame_zero_body_length() {
    // Valid: 0-length payload should produce empty string.
    let mut buf = Vec::new();
    buf.extend_from_slice(&0u32.to_le_bytes());
    let mut cursor = Cursor::new(&buf[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(String::new()));
}

#[test]
fn overlong_frame_rejected() {
    // Length prefix exceeding MAX_FRAME_SIZE must be rejected.
    let mut buf = Vec::new();
    buf.extend_from_slice(&(MAX_FRAME_SIZE + 1).to_le_bytes());
    // No body bytes — rejection should happen before trying to read body.
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn frame_at_max_size_boundary_accepted() {
    // A frame exactly at MAX_FRAME_SIZE with valid UTF-8 is accepted.
    // We test the read path: length = MAX_FRAME_SIZE, then valid bytes.
    let payload = "x".repeat(MAX_FRAME_SIZE as usize);
    let encoded = encode_frame(&payload);
    let mut cursor = Cursor::new(&encoded[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(payload));
}

#[test]
fn non_utf8_payload_rejected() {
    // Valid length prefix, but body contains invalid UTF-8 (0xFF byte).
    let invalid = vec![0xFFu8; 3];
    let mut buf = Vec::new();
    buf.extend_from_slice(&(invalid.len() as u32).to_le_bytes());
    buf.extend_from_slice(&invalid);
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn eof_on_length_prefix_returns_none() {
    // Zero bytes available for the 4-byte length prefix → clean EOF.
    let buf: [u8; 0] = [];
    let mut cursor = Cursor::new(&buf[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, None);
}

#[test]
fn partial_length_prefix_returns_error() {
    // Only 2 of 4 length bytes available.
    let buf = [0x01u8, 0x00];
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn write_frame_rejects_overlong_json() {
    let payload = "x".repeat((MAX_FRAME_SIZE + 1) as usize);
    let mut buf = Vec::new();
    let result = protocol::write_frame(&mut buf, &payload);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn write_frame_flushes_output() {
    let input = r#"{"test":true}"#;
    let mut buf = Vec::new();
    protocol::write_frame(&mut buf, input).unwrap();
    // The buffer has content (flush on Vec is a no-op, but write_all already wrote).
    assert!(!buf.is_empty());
    // Verify the frame content decodes back correctly.
    let mut cursor = Cursor::new(&buf[..]);
    let decoded = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(decoded, Some(input.to_string()));
}

#[test]
fn multiple_frames_read_sequentially() {
    let msgs = [
        r#"{"action":"get_otp","domain":"a.com"}"#,
        r#"{"action":"get_otp","domain":"b.com"}"#,
        r#"{"action":"get_otp","domain":"c.com"}"#,
    ];
    let mut buf = Vec::new();
    for msg in &msgs {
        protocol::write_frame(&mut buf, msg).unwrap();
    }

    let mut cursor = Cursor::new(&buf[..]);
    for expected in &msgs {
        let decoded = protocol::read_frame(&mut cursor)
            .unwrap()
            .expect("unexpected EOF");
        assert_eq!(decoded, *expected);
    }
    // No more frames.
    let drained = protocol::read_frame(&mut cursor).unwrap();
    assert_eq!(drained, None);
}

#[test]
fn write_frame_rejects_exact_max_plus_one() {
    let payload = "x".repeat((MAX_FRAME_SIZE + 1) as usize);
    let mut buf = Vec::new();
    let result = protocol::write_frame(&mut buf, &payload);
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
    assert!(buf.is_empty());
}
