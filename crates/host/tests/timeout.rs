//! Timeout and retry-loop tests for the native host.

use std::io::Cursor;

use otp_core::config::Config;
use otp_core::registry::DomainRegistry;
use otp_host::native;
use otp_host::protocol::{self, read_frame, MAX_FRAME_SIZE};

fn empty_registry() -> DomainRegistry {
    #[allow(clippy::expect_used)]
    DomainRegistry::load("[domains]\n", &Config::default()).expect("empty registry must parse")
}

#[allow(clippy::unwrap_used)]
fn encode_frame(json: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    protocol::write_frame(&mut buf, json, MAX_FRAME_SIZE).unwrap();
    buf
}

#[allow(clippy::expect_used)]
fn assert_error(response: &str, expected_msg: &str) {
    let parsed: serde_json::Value =
        serde_json::from_str(response).expect("response must be valid JSON");
    assert_eq!(parsed["ok"], false, "ok must be false: {response}");
    assert!(parsed["code"].is_null(), "code must be null: {response}");
    assert_eq!(
        parsed["message"].as_str().unwrap_or(""),
        expected_msg,
        "unexpected message: {response}"
    );
}

#[test]
fn nil_wait_window_returns_one_shot_result() {
    let request =
        r#"{"action":"get_otp","domain":"example.com","max_age_seconds":180,"wait_seconds":0}"#;
    let frame = encode_frame(request);
    let mut reader = Cursor::new(frame);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = Cursor::new(&writer[..]);
    let response = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_error(&response, "domain_not_configured");
}

#[test]
fn retry_loop_exits_on_permanent() {
    let request =
        r#"{"action":"get_otp","domain":"example.com","max_age_seconds":180,"wait_seconds":10}"#;
    let frame = encode_frame(request);
    let mut reader = Cursor::new(frame);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = Cursor::new(&writer[..]);
    let response = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    // domain_not_configured is permanent; the loop exits immediately.
    assert_error(&response, "domain_not_configured");
}

#[test]
fn invalid_request_on_malformed_payload() {
    let frame = encode_frame("not json");
    let mut reader = Cursor::new(frame);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = Cursor::new(&writer[..]);
    let response = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_error(&response, "invalid_request");
}

#[test]
fn wrong_action_returns_invalid_request() {
    let request = r#"{"action":"delete_otp","domain":"example.com"}"#;
    let frame = encode_frame(request);
    let mut reader = Cursor::new(frame);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = empty_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = Cursor::new(&writer[..]);
    let response = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_error(&response, "invalid_request");
}

fn configured_registry() -> DomainRegistry {
    #[allow(clippy::expect_used)]
    DomainRegistry::load(
        r#"[domains]
"example.com" = ["Example Inc"]
"#,
        &Config::default(),
    )
    .expect("registry must parse")
}

#[test]
fn wait_window_elapses_without_match_returns_timeout() {
    // Domain is configured, no messages arrive → no_matching_otp is
    // transient → retry until wait_seconds elapses → timeout.
    let request =
        r#"{"action":"get_otp","domain":"example.com","max_age_seconds":180,"wait_seconds":1}"#;
    let frame = encode_frame(request);
    let mut reader = Cursor::new(frame);
    let mut writer = Vec::new();
    let cfg = Config::default();
    let registry = configured_registry();

    native::serve(&mut reader, &mut writer, &cfg, &registry);

    let mut cursor = Cursor::new(&writer[..]);
    let response = read_frame(&mut cursor, MAX_FRAME_SIZE)
        .expect("should read a frame")
        .expect("frame should be Some");
    assert_error(&response, "timeout");
}
