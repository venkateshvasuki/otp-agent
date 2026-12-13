//! Expiry rejection tests — verify the engine returns `otp_expired`
//! when all matching candidates are stale, and freshness beats expiry.

use otp_core::config::Config;
use otp_core::engine::retrieve;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RawMessage, Source};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn cfg() -> Config {
    Config::default()
}

fn registry(c: &Config) -> DomainRegistry {
    DomainRegistry::load(
        r#"[domains]
"example.com" = ["Example Inc", "example.com"]
"#,
        c,
    )
    .unwrap_or_else(|e| panic!("test registry must load: {e}"))
}

fn req(max_age_seconds: u64) -> OtpRequest {
    OtpRequest {
        action: "get_otp".into(),
        domain: "example.com".into(),
        max_age_seconds,
        wait_seconds: 0,
        delivery_hint: None,
    }
}

fn msg(source: Source, sender: &str, body: &str, age_secs: u64) -> RawMessage {
    RawMessage {
        source,
        sender: sender.into(),
        received_at: now() - age_secs as i64,
        body: body.into(),
    }
}

#[test]
fn only_expired_candidates_returns_otp_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP: 123456", 30)];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

#[test]
fn multiple_expired_only_returns_otp_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 111111", 60),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 222222",
            90,
        ),
    ];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

#[test]
fn fresh_beats_expired_when_both_present() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 999999", 60),
        msg(Source::Mail, "no-reply@example.com", "OTP: 444444", 5),
    ];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("444444"));
}

#[test]
fn expired_plus_non_matching_fresh_returns_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 60),
        msg(Source::Sms, "Unrelated Sender", "Your code: 654321", 5),
    ];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}
