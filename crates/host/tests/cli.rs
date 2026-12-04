#![forbid(unsafe_code)]

use otp_core::types::RetrievalOutcome;
use otp_host::cli::{execute_get, GetArgs};
use serde_json::Value;

fn registry_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.json").to_owned()
}

fn messages_db_path() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../readers/tests/fixtures/chat_text.db"
    )
    .to_owned()
}

fn get_args(domain: &str) -> GetArgs {
    GetArgs {
        domain: domain.to_string(),
        source: "messages".to_string(),
        max_age_seconds: 365 * 86400,
        db_path: messages_db_path(),
        registry: registry_path(),
        debug: false,
    }
}

#[test]
fn get_valid_domain_returns_success_json() {
    let args = get_args("accounts.example.com");
    let outcome = execute_get(&args);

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
    let outcome = execute_get(&args);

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
    args.source = "mail".to_string();
    let outcome = execute_get(&args);

    assert!(!outcome.ok);
    assert_eq!(outcome.message, "invalid_request");
}

#[test]
fn debug_output_masks_code() {
    let outcome = RetrievalOutcome {
        ok: true,
        code: Some("123456".to_string()),
        source: Some(otp_core::types::Source::Imessage),
        message: "One matching recent code found".to_string(),
    };

    let dbg = format!("{outcome:?}");
    assert!(!dbg.contains("123456"), "Debug leaked OTP: {dbg}");
    assert!(dbg.contains("***"), "Debug should mask code: {dbg}");
}

#[test]
fn outcome_json_never_includes_message_body() {
    let args = get_args("accounts.example.com");
    let outcome = execute_get(&args);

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
