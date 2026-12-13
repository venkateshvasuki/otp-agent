use std::fs;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use otp_core::config::Config;
use otp_host::native;
use otp_host::protocol::{read_frame, write_frame, MAX_FRAME_SIZE};

/// Reader that returns a single valid frame then EOF.
struct SingleFrameReader {
    data: Vec<u8>,
    pos: usize,
}

impl Read for SingleFrameReader {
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

/// A temp mail store whose single `.emlx` carries a `Date:` header fixed in
/// the past, so "nothing is fresh" never depends on checkout timing.
struct StaleMailStore {
    root: String,
}

impl StaleMailStore {
    // Helper I/O: panicking on failure is the point.
    #[allow(clippy::expect_used)]
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("otp_host_stale_mail_{}_{}", std::process::id(), id));
        let msgs_dir = root.join("V10/mailbox/INBOX.mbox/Messages");
        fs::create_dir_all(&msgs_dir).expect("temp store dir");
        let content = "From: \"Example Inc\" <no-reply@example.com>\r\n\
Date: Mon, 01 Jan 2024 00:00:00 +0000\r\n\
Subject: Your verification code\r\n\
Message-ID: <stale1@example.com>\r\n\
Content-Type: text/plain\r\n\r\n\
Your verification code is 654321. It expires in 10 minutes.\r\n";
        let emlx = format!("{}\r\n{}", content.len(), content);
        fs::write(msgs_dir.join("1.emlx"), emlx).expect("temp emlx write");
        Self {
            root: root.to_string_lossy().to_string(),
        }
    }

    fn path(&self) -> &str {
        &self.root
    }
}

impl Drop for StaleMailStore {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Build a Config with a short server wait cap and deterministic source paths.
/// max_age_seconds=1 implies every message is too old → no_matching_otp.
fn timeout_config(mail_path: &str) -> Config {
    Config {
        default_registry_path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml")
            .to_string(),
        default_db_path: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../readers/tests/fixtures/chat_text.db"
        )
        .to_string(),
        default_mail_path: mail_path.to_string(),
        server_max_wait_seconds: 3,
        ..Config::default()
    }
}

#[test]
fn wait_window_no_match_returns_timeout() {
    // max_age=1 filters every fixture message → no_matching_otp.
    // Retry loop runs until wait window expires → returns "timeout".
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 1,
        "wait_seconds": 2,
        "delivery_hint": null
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, MAX_FRAME_SIZE).unwrap();

    let mut reader = SingleFrameReader {
        data: frame_buf,
        pos: 0,
    };
    let mut writer = Vec::new();
    let store = StaleMailStore::new();
    let cfg = timeout_config(store.path());

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed >= Duration::from_secs(2),
        "timeout should wait >= 2s, got {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(5),
        "timeout should not exceed wait window by much, got {elapsed:?}"
    );

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "timeout");
}

#[test]
fn zero_wait_seconds_no_retry() {
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 1,
        "wait_seconds": 0,
        "delivery_hint": null
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, MAX_FRAME_SIZE).unwrap();

    let mut reader = SingleFrameReader {
        data: frame_buf,
        pos: 0,
    };
    let mut writer = Vec::new();
    let store = StaleMailStore::new();
    let cfg = timeout_config(store.path());

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(1),
        "zero wait should be fast, got {elapsed:?}"
    );

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "no_matching_otp");
}

#[test]
fn wait_seconds_clamped_to_server_cap() {
    // Request asks for 5s; server cap is 1s → the window must be 1s, not 5s.
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 1,
        "wait_seconds": 5,
        "delivery_hint": null
    })
    .to_string();

    let mut frame_buf = Vec::new();
    write_frame(&mut frame_buf, &request, MAX_FRAME_SIZE).unwrap();

    let mut reader = SingleFrameReader {
        data: frame_buf,
        pos: 0,
    };
    let mut writer = Vec::new();
    let store = StaleMailStore::new();
    let cfg = Config {
        server_max_wait_seconds: 1,
        ..timeout_config(store.path())
    };

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(2),
        "clamped window should finish in ~1s, got {elapsed:?}"
    );

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "timeout");
}
