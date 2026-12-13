use std::io::{self, Read};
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

/// Build a Config with short server caps and working source paths.
/// max_age_seconds=1 implies all fixture messages are too old → no_matching_otp.
fn timeout_config() -> Config {
    Config {
        default_registry_path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml")
            .to_string(),
        default_db_path: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../readers/tests/fixtures/chat_text.db"
        )
        .to_string(),
        default_mail_path: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emlx").to_string(),
        server_max_wait_seconds: 3,
        ..Config::default()
    }
}

#[test]
fn wait_window_no_match_returns_timeout() {
    // max_age=1 filters all fixture messages → no_matching_otp.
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
    let cfg = timeout_config();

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
    let cfg = timeout_config();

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
