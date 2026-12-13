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

// ── duplicate messages (same code, both sources) → one result ──

#[test]
fn duplicate_messages_same_code_both_sources_returns_one() {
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

#[test]
fn duplicate_messages_same_code_same_source_returns_one() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 5),
        msg(Source::Sms, "Example Inc", "OTP: 123456", 5),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

#[test]
fn same_code_twice_in_one_message_returns_one() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(
        Source::Sms,
        "Example Inc",
        "OTP: 123456. Repeat: 123456",
        5,
    )];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

// ── a message with two codes → ambiguous_otp ──

#[test]
fn single_message_with_two_distinct_codes_returns_ambiguous() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(
        Source::Sms,
        "Example Inc",
        "OTP: 123456 and also 654321",
        5,
    )];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "ambiguous_otp");
}

#[test]
fn two_messages_two_distinct_codes_returns_ambiguous() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 111111", 5),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 222222",
            5,
        ),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "ambiguous_otp");
}

// ── newer unrelated code not matching the domain → ignored by domain binding ──

#[test]
fn newer_code_from_non_matching_sender_ignored() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 30),
        msg(Source::Sms, "Unrelated Sender", "Your code is 654321", 5),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

#[test]
fn newer_code_from_non_matching_email_sender_ignored() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 30),
        msg(
            Source::Mail,
            "noreply@other.com",
            "Security code: 999999",
            5,
        ),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
}

#[test]
fn only_non_matching_sender_returns_no_matching_otp() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(
        Source::Sms,
        "Unrelated Sender",
        "Your OTP is 123456",
        5,
    )];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "no_matching_otp");
}

#[test]
fn matching_sender_expired_non_matching_fresh_returns_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 123456", 60),
        msg(Source::Sms, "Unrelated Sender", "Your code is 654321", 5),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(10), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

// ── multi-candidate edge cases ──

#[test]
fn three_distinct_codes_returns_ambiguous() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 111111", 5),
        msg(Source::Sms, "Example Inc", "OTP: 222222", 5),
        msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 333333",
            5,
        ),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "ambiguous_otp");
}

#[test]
fn unique_match_returns_ok() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP is 123456", 5)];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("123456"));
    assert_eq!(outcome.source, Some(Source::Sms));
}

#[test]
fn no_messages_returns_no_matching_otp() {
    let c = cfg();
    let reg = registry(&c);
    let reader = StaticReader { msgs: vec![] };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "no_matching_otp");
}

#[test]
fn domain_not_configured_returns_error() {
    let c = cfg();
    let reg = registry(&c);
    let r = OtpRequest {
        action: "get_otp".into(),
        domain: "unknown.com".into(),
        max_age_seconds: 300,
        wait_seconds: 5,
        delivery_hint: None,
    };
    let msgs = vec![msg(Source::Sms, "Someone", "OTP: 123456", 5)];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &r, &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "domain_not_configured");
}

#[test]
fn only_expired_matching_messages_returns_otp_expired() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP: 123456", 60)];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(10), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "otp_expired");
}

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

#[test]
fn fresh_beats_expired_when_both_present() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![
        msg(Source::Sms, "Example Inc", "OTP: 999999", 60),
        msg(Source::Mail, "no-reply@example.com", "OTP: 444444", 5),
    ];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(10), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("444444"));
}

#[test]
fn message_without_otp_keyword_returns_no_matching_otp() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(
        Source::Sms,
        "Example Inc",
        "Hello, here is 123456 for you",
        5,
    )];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "no_matching_otp");
}

#[test]
fn subdomain_email_sender_matches_alias() {
    let c = cfg();
    let reg = registry(&c);
    let msgs = vec![msg(
        Source::Mail,
        "noreply@mail.example.com",
        "Security code: 777777",
        3,
    )];
    let reader = StaticReader { msgs };
    let outcome = retrieve(&reg, &req(300), &[&reader], &c);
    assert!(outcome.ok);
    assert_eq!(outcome.code.as_deref(), Some("777777"));
}
