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

/// A temp mail store so tests never depend on committed fixture timing.
struct TempMailStore {
    root: String,
}

impl TempMailStore {
    // Helper I/O: panicking on failure is the point.
    #[allow(clippy::expect_used)]
    fn new(dir_name: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("otp_host_{dir_name}_{}_{}", std::process::id(), id));
        let msgs_dir = root.join("V10/mailbox/INBOX.mbox/Messages");
        fs::create_dir_all(&msgs_dir).expect("temp store dir");
        Self {
            root: root.to_string_lossy().to_string(),
        }
    }

    /// One message dated Jan 2024 — outside any recent window, deterministically.
    #[allow(clippy::expect_used)]
    fn stale() -> Self {
        let store = Self::new("stale_mail");
        let msgs_dir = std::path::Path::new(&store.root).join("V10/mailbox/INBOX.mbox/Messages");
        let content = "From: \"Example Inc\" <no-reply@example.com>\r\n\
Date: Mon, 01 Jan 2024 00:00:00 +0000\r\n\
Subject: Your verification code\r\n\
Message-ID: <stale1@example.com>\r\n\
Content-Type: text/plain\r\n\r\n\
Your verification code is 654321. It expires in 10 minutes.\r\n";
        let emlx = format!("{}\r\n{}", content.len(), content);
        fs::write(msgs_dir.join("1.emlx"), emlx).expect("temp emlx write");
        store
    }

    /// One fresh message per body; without a `Date:` header the reader falls
    /// back to mtime, so every message is within any recent window.
    #[allow(clippy::expect_used)]
    fn fresh(bodies: &[&str]) -> Self {
        let store = Self::new("fresh_mail");
        let msgs_dir = std::path::Path::new(&store.root).join("V10/mailbox/INBOX.mbox/Messages");
        for (i, body) in bodies.iter().enumerate() {
            let content = format!(
                "From: \"Example Inc\" <no-reply@example.com>\r\n\
Subject: Your verification code\r\n\
Message-ID: <fresh{i}@example.com>\r\n\
Content-Type: text/plain\r\n\r\n\
{body}\r\n"
            );
            let emlx = format!("{}\r\n{}", content.len(), content);
            fs::write(msgs_dir.join(format!("{}.emlx", i + 1)), emlx).expect("temp emlx write");
        }
        store
    }

    fn path(&self) -> &str {
        &self.root
    }
}

impl Drop for TempMailStore {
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
    let store = TempMailStore::stale();
    let cfg = timeout_config(store.path());

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed >= Duration::from_secs(2),
        "timeout should wait >= 2s, got {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "timeout should finish near the window, got {elapsed:?}"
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
    let store = TempMailStore::stale();
    let cfg = timeout_config(store.path());

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(3),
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
    let store = TempMailStore::stale();
    let cfg = Config {
        server_max_wait_seconds: 1,
        ..timeout_config(store.path())
    };

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(4),
        "clamped window should finish near 1s, got {elapsed:?}"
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
fn ambiguous_otp_is_final_without_retry() {
    // Two fresh, distinct codes from a matching sender → ambiguous_otp, which
    // is final: the host must return immediately instead of retrying.
    // (otp_expired cannot occur through serve(): the readers filter by age
    // before the engine sees messages, so the engine's expiry classification
    // is pinned by the core tests instead.)
    let request = serde_json::json!({
        "action": "get_otp",
        "domain": "accounts.example.com",
        "max_age_seconds": 300,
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
    let store = TempMailStore::fresh(&[
        "Your verification code is 111111. It expires in 10 minutes.",
        "Your verification code is 222222. It expires in 10 minutes.",
    ]);
    let cfg = timeout_config(store.path());

    let start = Instant::now();
    native::serve(&mut reader, &mut writer, &cfg);
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(1),
        "a final outcome must not retry, got {elapsed:?}"
    );

    let mut cursor = io::Cursor::new(&writer[..]);
    let frame = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    let parsed: serde_json::Value =
        serde_json::from_str(&frame).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false);
    assert_eq!(parsed["message"], "ambiguous_otp");
}
