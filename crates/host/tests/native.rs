use std::io::{self, Read, Write};

use otp_core::config::Config;
use otp_host::native::{self, ERROR_RESPONSE_JSON};
use otp_host::protocol::{self, read_frame, MAX_FRAME_SIZE};

/// Reader that returns a partial length prefix then EOF.
struct PartialPrefixReader {
    data: Vec<u8>,
    pos: usize,
}

impl Read for PartialPrefixReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[test]
fn frame_error_writes_error_response() {
    // 2 bytes of a 4-byte prefix then EOF → InvalidRequest.
    let reader_data = vec![0x01, 0x00];
    let mut reader = PartialPrefixReader {
        data: reader_data,
        pos: 0,
    };
    let mut writer = Vec::new();
    let cfg = Config::default();

    native::serve(&mut reader, &mut writer, &cfg);

    // Exactly one frame: the error response.
    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_eq!(frame, ERROR_RESPONSE_JSON);

    // Const matches the serialized RetrievalOutcome.
    use otp_core::types::RetrievalOutcome;
    let outcome = RetrievalOutcome {
        ok: false,
        code: None,
        source: None,
        message: "invalid_request".to_string(),
    };
    let serialized = serde_json::to_string(&outcome).expect("serialization cannot fail");
    assert_eq!(ERROR_RESPONSE_JSON, serialized);
}

/// Writer that fails on every write.
struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_failure_exits_cleanly() {
    // Valid frame in; echo write fails → loop exits without panic.
    let mut frame_buf = Vec::new();
    protocol::write_frame(&mut frame_buf, r#"{"ping":true}"#, MAX_FRAME_SIZE).unwrap();
    // The frame body triggers a write, which fails → serve breaks.
    let mut reader = io::Cursor::new(frame_buf);
    // But wait — serve first reads and then writes. Construct a reader
    // that returns a valid frame, and a writer that fails on write_all.

    let mut writer = FailingWriter;
    let cfg = Config::default();

    // Must not panic.
    native::serve(&mut reader, &mut writer, &cfg);
}

#[test]
fn valid_request_includes_config() {
    // A valid message gets an echo response that also includes config.
    let request = r#"{"action":"get_otp","domain":"example.com"}"#;
    let mut frame_buf = Vec::new();
    protocol::write_frame(&mut frame_buf, request, MAX_FRAME_SIZE).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    let cfg = Config::default();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["echo"], serde_json::json!(request));
    let config = &parsed["config"];
    assert!(
        config["otp_keywords"].is_null(),
        "otp_keywords must not be sent"
    );
    assert!(config["non_otp_types"].is_array());
    assert!(
        config["non_otp_types"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("password")),
        "non_otp_types must include 'password'"
    );
    assert_eq!(config["native_timeout_ms"].as_u64(), Some(30_000));
}
