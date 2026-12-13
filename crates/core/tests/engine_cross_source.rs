use otp_core::config::Config;
use otp_core::engine::{retrieve, SourceReader};
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RawMessage, Source, TimeWindow};
use std::time::{SystemTime, UNIX_EPOCH};

struct StaticReader {
    msgs: Vec<RawMessage>,
}

impl SourceReader for StaticReader {
    fn read(&self, _window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
        Ok(self.msgs.clone())
    }
}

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

// ── cross-source agreement → one result ──

#[test]
fn cross_source_agreement_returns_one() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 5),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 123456",
            10,
        ),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

// ── cross-source conflict → ambiguous_otp ──

#[test]
fn cross_source_conflict_returns_ambiguous() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 111111", 5),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 222222",
            10,
        ),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "ambiguous_otp");
}

// ── mail source only, unique match → ok ──

#[test]
fn mail_only_unique_match_returns_ok() {
    let c = cfg();
    let reg = registry(&c);
    let merged = vec![msg(
        Source::Mail,
        "no-reply@example.com",
        "Your security code is 888888",
        15,
    )];
    let reader = StaticReader { msgs: merged };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("888888"));
    assert_eq!(outcome.source, Some(Source::Mail));
}

// ── messages source only, unique match → ok ──

#[test]
fn messages_only_unique_match_returns_ok() {
    let c = cfg();
    let reg = registry(&c);
    let merged = vec![msg(Source::Sms, "Example Inc", "Your OTP is 123456", 5)];
    let reader = StaticReader { msgs: merged };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
    assert_eq!(outcome.source, Some(Source::Sms));
}

// ── both sources empty → fail closed ──

#[test]
fn no_messages_from_either_source_returns_fail_closed() {
    let c = cfg();
    let reg = registry(&c);
    let reader = StaticReader { msgs: vec![] };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "no_matching_otp");
}

// ── cross-source dedup: same code in both sources → one result ──

#[test]
fn cross_source_same_code_from_both_sources_returns_one() {
    let c = cfg();
    let reg = registry(&c);
    let merged = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 2),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Your code is 123456",
            4,
        ),
    ];
    let reader = StaticReader { msgs: merged };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

// ── cross-source freshness: fresh code from one source beats expired from other ──

#[test]
fn cross_source_fresh_beats_expired() {
    let c = cfg();
    let reg = registry(&c);
    let merged = vec![
        msg(Source::Sms, "Example Inc", "OTP: 999999", 60),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Security code: 444444",
            5,
        ),
    ];
    let reader = StaticReader { msgs: merged };
    let outcome = retrieve(&reg, &req(10), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("444444"));
}
