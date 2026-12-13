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
        wait_seconds: 5,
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

// ── only expired candidates → otp_expired ──

#[test]
fn only_expired_matching_messages_returns_otp_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP: 123456", 60)];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

#[test]
fn only_expired_across_sources_returns_otp_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 60),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 888888",
            120,
        ),
    ];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

#[test]
fn expired_matching_sender_fresh_non_matching_returns_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 60),
        msg(Source::Sms, "Unrelated Sender", "Your code is 654321", 5),
    ];
    let outcome = retrieve(&reg, &req(10), &msgs, &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}
