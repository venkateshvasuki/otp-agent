use std::io::{self, Read, Write};

use otp_core::config::Config;
use otp_core::registry::DomainRegistry;
use otp_host::native::{self, ERROR_RESPONSE_JSON};
use otp_host::protocol::{self, read_frame, MAX_FRAME_SIZE};

fn empty_registry() -> DomainRegistry {
    #[allow(clippy::expect_used)]
    DomainRegistry::load("[domains]\n", &Config::default()).expect("empty registry must parse")
}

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
    let reader_data = vec![0x01, 0x00];
    let mut reader = PartialPrefixReader {
        data: reader_data,
        pos: 0,
    };
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_eq!(frame, ERROR_RESPONSE_JSON);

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
    let mut frame_buf = Vec::new();
    protocol::write_frame(&mut frame_buf, "not valid json", MAX_FRAME_SIZE).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = FailingWriter;
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);
}

#[test]
fn unregistered_domain_returns_domain_not_configured() {
    let request =
        r#"{"action":"get_otp","domain":"example.com","max_age_seconds":180,"wait_seconds":0}"#;
    let mut frame_buf = Vec::new();
    protocol::write_frame(&mut frame_buf, request, MAX_FRAME_SIZE).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["code"], serde_json::Value::Null);
    assert_eq!(parsed["source"], serde_json::Value::Null);
    assert_eq!(parsed["message"], "domain_not_configured");
}
