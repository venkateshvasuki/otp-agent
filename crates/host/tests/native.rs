mod common;
use common::frame_cap;

use std::fs;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use otp_core::config::Config;
use otp_host::native;
use otp_host::protocol::{read_frame, write_frame};

/// A temp mail store whose `.emlx` mtime is "now".
///
/// The fixture `.emlx` has no `Date:` header, so the mail reader falls back
/// to the file mtime; writing a copy at test time keeps retrieval tests
/// inside the server-side age cap instead of riding the checkout's mtime.
struct FreshMailStore {
    root: String,
}

impl FreshMailStore {
    // Helper I/O: panicking on failure is the point.
    #[allow(clippy::expect_used)]
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("otp_host_mail_test_{}_{}", std::process::id(), id));
        let msgs_dir = root.join("V10/mailbox/INBOX.mbox/Messages");
        fs::create_dir_all(&msgs_dir).expect("temp store dir");
        fs::write(
            msgs_dir.join("1.emlx"),
            include_str!("fixtures/emlx/V10/mailbox/INBOX.mbox/Messages/1.emlx"),
        )
        .expect("temp emlx write");
        Self {
            root: root.to_string_lossy().to_string(),
        }
    }

    fn path(&self) -> &str {
        &self.root
    }
}

impl Drop for FreshMailStore {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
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
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert!(parsed["code"].is_null());
    assert!(parsed["source"].is_null());
    assert_eq!(parsed["message"], "invalid_request");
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
    write_frame(&mut frame_buf, r#"{"ping":true}"#, frame_cap()).unwrap();
    let mut reader = io::Cursor::new(frame_buf);

    let mut writer = FailingWriter;
    let cfg = Config::default();

    // Must not panic.
    native::serve(&mut reader, &mut writer, &cfg);
}

#[test]
fn unknown_action_returns_invalid_request() {
    let request = r#"{"action":"unknown_action","domain":"example.com","max_age_seconds":300,"wait_seconds":0}"#;
    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, request, frame_cap()).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    let cfg = Config::default();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "invalid_request");
}

#[test]
fn malformed_json_returns_invalid_request() {
    let request = "not valid json";
    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, request, frame_cap()).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    let cfg = Config::default();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "invalid_request");
}

#[test]
fn malformed_domain_returns_invalid_domain() {
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "https://example.com/path",
        "max_age_seconds": 300,
        "wait_seconds": 0,
    })
    .to_string();
    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, frame_cap()).unwrap();
    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    native::serve(&mut reader, &mut writer, &fixture_config());
    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("frame")
        .expect("some");
    let parsed: serde_json::Value = serde_json::from_str(&frame).expect("json");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "invalid_domain");
}

#[test]
fn unknown_domain_returns_domain_not_configured() {
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "unknown.example.com",
        "max_age_seconds": 300,
        "wait_seconds": 0,
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, frame_cap()).unwrap();

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();
    let cfg = fixture_config();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "domain_not_configured");
}

fn temp_status_path() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir()
        .join(format!(
            "otp_host_status_{}_{}.json",
            std::process::id(),
            id
        ))
        .to_string_lossy()
        .to_string()
}

/// Build a Config that points source paths at synthetic fixtures.
fn fixture_config() -> Config {
    Config {
        default_registry_path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml")
            .to_string(),
        default_db_path: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../readers/tests/fixtures/chat_text.db"
        )
        .to_string(),
        default_mail_path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emlx").to_string(),
        default_status_path: temp_status_path(),
        ..Config::default()
    }
}

#[test]
fn known_domain_returns_otp_code() {
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 31_536_000,
        "wait_seconds": 0,
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, frame_cap()).unwrap();

    let store = FreshMailStore::new();
    let cfg = Config {
        default_mail_path: store.path().to_string(),
        ..fixture_config()
    };

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], true);
    assert!(parsed["code"].is_string());
    let code = parsed["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    assert!(parsed["source"].is_string());
    assert!(parsed["config"]["non_otp_types"].is_array());
    assert_eq!(parsed["config"]["native_timeout_ms"], 30_000);
    assert!(parsed["config"]["wait_seconds"].as_u64().unwrap() <= 30);
    let status: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cfg.default_status_path).expect("status file"))
            .expect("status json");
    assert!(status["host_last_seen_at"].is_i64());
    assert_eq!(status["last_retrieval"]["domain"], "accounts.example.com");
    assert!(status["last_retrieval"]["source"].is_string());
    assert_eq!(status["last_retrieval"]["ok"], true);
}

#[test]
fn extension_bare_shape_parses_and_returns_code() {
    // The extension sends only {action, domain}; serde defaults must carry
    // the rest so the real client shape never dead-ends at invalid_request.
    let request = r#"{"action":"get_otp","domain":"accounts.example.com"}"#;
    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, request, frame_cap()).unwrap();

    let store = FreshMailStore::new();
    let cfg = Config {
        default_mail_path: store.path().to_string(),
        ..fixture_config()
    };

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], true);
    assert!(parsed["code"].is_string());
}

#[test]
fn messages_unavailable_mail_succeeds() {
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 31_536_000,
        "wait_seconds": 0,
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, frame_cap()).unwrap();

    let store = FreshMailStore::new();
    let cfg = Config {
        default_db_path: "/nonexistent/chat.db".to_string(),
        default_mail_path: store.path().to_string(),
        ..fixture_config()
    };

    let mut reader = io::Cursor::new(frame_buf);
    let mut writer = Vec::new();

    native::serve(&mut reader, &mut writer, &cfg);

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, frame_cap())
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], true);
    assert!(parsed["code"].is_string());
    let code = parsed["code"].as_str().unwrap();
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    assert!(parsed["source"].is_string());
}
