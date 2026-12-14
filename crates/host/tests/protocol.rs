use std::io::{self, Cursor, Read};

use otp_core::config::Config;
use otp_core::error::OtpError;
use otp_host::protocol;

/// The frame cap the tests exercise: the committed config value.
fn frame_cap() -> u32 {
    Config::default().max_frame_size
}

/// Helper: encode a JSON string into a length-prefixed frame buffer.
#[allow(clippy::unwrap_used)]
fn encode_frame(json: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    protocol::write_frame(&mut buf, json, frame_cap()).unwrap();
    buf
}

#[test]
fn round_trips() {
    let cases = [
        r#"{"action":"get_otp","domain":"example.com"}"#,
        "{}",
        // multi-byte chars catch bytes-vs-char length bugs
        r#"{"domain":"café.com","code":"★"}"#,
    ];
    for input in cases {
        let encoded = encode_frame(input);
        let mut cursor = Cursor::new(&encoded[..]);
        let decoded = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
        assert_eq!(
            decoded,
            Some(input.to_string()),
            "round-trip failed for: {input}"
        );
    }
}

#[test]
fn literal_bytes_little_endian() {
    // "{}" → 2 bytes → LE [0x02, 0x00, 0x00, 0x00, b'{', b'}']
    let mut write_buf = Vec::new();
    protocol::write_frame(&mut write_buf, "{}", frame_cap()).unwrap();
    assert_eq!(write_buf, [0x02, 0x00, 0x00, 0x00, b'{', b'}']);

    // read_frame accepts the same literal bytes.
    let read_buf = [0x02, 0x00, 0x00, 0x00, b'{', b'}'];
    let mut cursor = Cursor::new(&read_buf[..]);
    let decoded = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
    assert_eq!(decoded, Some("{}".to_string()));
}

#[test]
fn truncated_frame_missing_body_bytes() {
    // Length prefix claims 1024 bytes but only 10 bytes follow.
    let mut buf = Vec::new();
    buf.extend_from_slice(&1024u32.to_le_bytes());
    buf.extend_from_slice(b"only ten");
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn zero_length_frame_returns_empty() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&0u32.to_le_bytes());
    let mut cursor = Cursor::new(&buf[..]);
    let decoded = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
    assert_eq!(decoded, Some(String::new()));
}

#[test]
fn overlong_frame_rejected() {
    // Length exceeding frame_cap() rejected before reading body.
    let mut buf = Vec::new();
    buf.extend_from_slice(&(frame_cap() + 1).to_le_bytes());
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn frame_at_max_size_boundary_accepted() {
    // Exactly frame_cap() with valid UTF-8 — off-by-one guard.
    let payload = "x".repeat(frame_cap() as usize);
    let encoded = encode_frame(&payload);
    let mut cursor = Cursor::new(&encoded[..]);
    let decoded = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
    assert_eq!(decoded, Some(payload));
}

#[test]
fn non_utf8_payload_rejected() {
    let invalid = vec![0xFFu8; 3];
    let mut buf = Vec::new();
    buf.extend_from_slice(&(invalid.len() as u32).to_le_bytes());
    buf.extend_from_slice(&invalid);
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn eof_on_length_prefix_returns_none() {
    let buf: [u8; 0] = [];
    let mut cursor = Cursor::new(&buf[..]);
    let decoded = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
    assert_eq!(decoded, None);
}

#[test]
fn partial_length_prefix_returns_error() {
    // Only 2 of 4 length bytes — EOF mid-prefix.
    let buf = [0x01u8, 0x00];
    let mut cursor = Cursor::new(&buf[..]);
    let result = protocol::read_frame(&mut cursor, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}

#[test]
fn write_frame_rejects_overlong_json() {
    let payload = "x".repeat((frame_cap() + 1) as usize);
    let mut buf = Vec::new();
    let result = protocol::write_frame(&mut buf, &payload, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
    assert!(buf.is_empty());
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
        protocol::write_frame(&mut buf, msg, frame_cap()).unwrap();
    }

    let mut cursor = Cursor::new(&buf[..]);
    for expected in &msgs {
        let decoded = protocol::read_frame(&mut cursor, frame_cap())
            .unwrap()
            .expect("unexpected EOF");
        assert_eq!(decoded, *expected);
    }
    let drained = protocol::read_frame(&mut cursor, frame_cap()).unwrap();
    assert_eq!(drained, None);
}

// ---- protocol.rs retry and IO-error coverage ----

/// Returns `Err(Interrupted)` the first `skip` calls, then delegates.
struct InterruptedReader<'a> {
    inner: &'a [u8],
    pos: usize,
    interrupt_remaining: usize,
    /// If set, after interrupts are exhausted, return this error instead of data.
    fail_after: Option<io::ErrorKind>,
}

impl<'a> InterruptedReader<'a> {
    fn new(inner: &'a [u8], interrupt_count: usize) -> Self {
        Self {
            inner,
            pos: 0,
            interrupt_remaining: interrupt_count,
            fail_after: None,
        }
    }

    fn with_fail_after(mut self, kind: io::ErrorKind) -> Self {
        self.fail_after = Some(kind);
        self
    }
}

impl Read for InterruptedReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.interrupt_remaining > 0 {
            self.interrupt_remaining -= 1;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "fake interrupt"));
        }
        if let Some(kind) = self.fail_after {
            self.fail_after = None;
            return Err(io::Error::new(kind, "fake IO error"));
        }
        if self.pos >= self.inner.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.inner.len() - self.pos);
        buf[..n].copy_from_slice(&self.inner[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[test]
fn read_frame_retries_on_interrupted() {
    let frame = encode_frame(r#"{"ok":true}"#);
    // 3 interrupts in the length-prefix loop, then data.
    let mut reader = InterruptedReader::new(&frame, 3);
    let decoded = protocol::read_frame(&mut reader, frame_cap()).unwrap();
    assert_eq!(decoded, Some(r#"{"ok":true}"#.to_string()));
}

#[test]
fn read_frame_non_interrupted_io_error_is_fatal() {
    let frame = encode_frame(r#"{"ok":true}"#);
    // 2 interrupts, then a non-Interrupted IO error.
    let mut reader =
        InterruptedReader::new(&frame, 2).with_fail_after(io::ErrorKind::PermissionDenied);
    let result = protocol::read_frame(&mut reader, frame_cap());
    assert!(matches!(result, Err(OtpError::InvalidRequest)));
}
