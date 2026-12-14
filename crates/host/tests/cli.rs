#![forbid(unsafe_code)]

use otp_core::config::Config;
use otp_core::types::Source;
use otp_host::cli::{execute_get, GetArgs};
use serde_json::Value;

fn registry_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml").to_owned()
}

fn messages_db_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../readers/tests/fixtures/chat_text.db"
    )
    .to_owned()
}

fn mail_store_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/emlx").to_owned()
}

fn get_args(domain: &str) -> GetArgs {
    GetArgs {
        domain: domain.to_string(),
        source: "messages".to_string(),
        max_age_seconds: 365 * 86400,
        db_path: Some(messages_db_path()),
        mail_path: None,
        gmail_token: None,
        registry: Some(registry_path()),
        debug: false,
    }
}

#[test]
fn get_valid_domain_returns_success_json() {
    let args = get_args("accounts.example.com");
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(
        outcome.ok,
        "expected ok=true, got message={}",
        outcome.message
    );
    assert!(outcome.code.is_some(), "expected a code");

    let code = outcome.code.as_deref().unwrap();
    assert_eq!(code.len(), 6, "expected 6-digit OTP, got {code}");
    assert!(
        code.chars().all(|c| c.is_ascii_digit()),
        "code must be all digits"
    );

    assert!(outcome.source.is_some(), "source must be present");
    assert_eq!(outcome.message, "One matching recent code found");

    let json = serde_json::to_string(&outcome).unwrap();
    let parsed: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["code"], code);
    assert!(parsed["source"].is_string());
    assert_eq!(parsed["message"], "One matching recent code found");
}

#[test]
fn get_unknown_domain_returns_error_json() {
    let args = get_args("unknown.example.com");
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert!(outcome.code.is_none());
    assert!(outcome.source.is_none());
    assert_eq!(outcome.message, "domain_not_configured");

    let json = serde_json::to_string(&outcome).unwrap();
    let parsed: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["ok"], false);
    assert!(parsed["code"].is_null());
    assert!(parsed["source"].is_null());
    assert_eq!(parsed["message"], "domain_not_configured");
}

#[test]
fn get_unsupported_source_returns_invalid_request() {
    let mut args = get_args("accounts.example.com");
    args.source = "unknown".to_string();
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "invalid_request");
}

#[test]
fn get_gmail_source_without_token_returns_access_denied() {
    let mut args = get_args("accounts.example.com");
    args.source = "gmail".to_string();
    args.gmail_token = Some("/nonexistent/gmail-token".to_string());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "access_denied");
}

#[test]
fn get_missing_registry_returns_invalid_request() {
    let mut args = get_args("accounts.example.com");
    args.registry = Some("/nonexistent/path/registry.toml".to_string());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "invalid_request");
}

#[test]
fn get_malformed_registry_returns_invalid_request() {
    let mut args = get_args("accounts.example.com");
    // Point to something that exists but is not valid TOML — the chat.db fixture file.
    args.registry = Some(messages_db_path());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "invalid_request");
}

#[test]
fn debug_flag_masks_code() {
    let mut args = get_args("accounts.example.com");
    args.debug = true;
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);
    assert!(outcome.ok);

    let dbg = format!("{outcome:?}");
    assert!(!dbg.contains(outcome.code.as_deref().unwrap_or_default()));
    assert!(dbg.contains("***"));
}

#[test]
fn outcome_json_never_includes_message_body() {
    let args = get_args("accounts.example.com");
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    let json = serde_json::to_string(&outcome).unwrap();
    assert!(
        !json.contains("Your code is"),
        "JSON must not contain message body: {json}"
    );
    assert!(
        !json.contains("OTP:"),
        "JSON must not contain message text: {json}"
    );
}

// ── source: all (both sources queried, merged) ──

#[test]
fn get_source_all_fails_closed_when_sources_disagree() {
    let mut args = get_args("accounts.example.com");
    args.source = "all".to_string();
    args.mail_path = Some(mail_store_path());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    // Both sources return different codes → ambiguous_otp (fail closed)
    assert!(!outcome.ok);
    assert_eq!(outcome.message, "ambiguous_otp");
}

// ── source: mail ──

#[test]
fn get_source_mail_returns_success() {
    let mut args = get_args("accounts.example.com");
    args.source = "mail".to_string();
    args.mail_path = Some(mail_store_path());
    args.db_path = None;
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(outcome.ok, "expected ok, got message={}", outcome.message);
    assert!(outcome.code.is_some());
    assert_eq!(outcome.source, Some(Source::Mail));
}

// ── source: mail, nonexistent store → mail_unavailable ──

#[test]
fn get_source_mail_nonexistent_store_returns_error() {
    let mut args = get_args("accounts.example.com");
    args.source = "mail".to_string();
    args.mail_path = Some("/nonexistent/mail/store".to_string());
    args.db_path = None;
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "mail_unavailable");
}

// ── source: all, mail unavailable, messages succeeds → ok (degradation) ──

#[test]
fn get_source_all_mail_unavailable_messages_succeeds() {
    let mut args = get_args("accounts.example.com");
    args.source = "all".to_string();
    args.mail_path = Some("/nonexistent/mail/store".to_string());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(outcome.ok, "messages should succeed even if mail is down");
    assert!(outcome.code.is_some());
}

// ── source: all, both sources unavailable → fail closed ──

#[test]
fn get_source_all_both_unavailable_returns_fail_closed() {
    let mut args = get_args("accounts.example.com");
    args.source = "all".to_string();
    args.db_path = Some("/nonexistent/chat.db".to_string());
    args.mail_path = Some("/nonexistent/mail/store".to_string());
    let cfg = Config::default();
    let outcome = execute_get(&args, &cfg);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "messages_db_unavailable");
}
