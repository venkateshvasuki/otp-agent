use otp_core::config::Config;
use otp_core::registry::{DomainRegistry, RegistryError};

fn cfg() -> Config {
    Config::default()
}

// -- fixture loading ------------------------------------------------------

#[test]
fn load_fixture_registry() {
    let toml = include_str!("fixtures/domains.toml");
    let reg = DomainRegistry::load(toml, &cfg()).expect("fixture domains.toml must be valid");

    let aliases = reg.lookup("accounts.example.com").unwrap();
    assert_eq!(aliases, &["example".to_string(), "example.com".to_string()]);

    let aliases = reg.lookup("login.example.org").unwrap();
    assert_eq!(
        aliases,
        &["example org".to_string(), "example.org".to_string()]
    );

    let aliases = reg.lookup("mybank.com").unwrap();
    assert_eq!(aliases, &["mybank".to_string(), "mybank.com".to_string()]);

    let aliases = reg.lookup("secure.mybank.com").unwrap();
    assert_eq!(aliases, &["mybank".to_string(), "mybank.com".to_string()]);
}

#[test]
fn fixture_lookup_normalized() {
    let toml = include_str!("fixtures/domains.toml");
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();

    // Mixed case
    assert!(reg.lookup("MyBank.COM").is_some());
    // Port
    assert!(reg.lookup("mybank.com:8443").is_some());
    // Trailing dot
    assert!(reg.lookup("mybank.com.").is_some());
}

// -- exact hostname match -------------------------------------------------

#[test]
fn exact_hostname_match() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("accounts.example.com").is_some());
}

// -- normalization: trailing dot / port / case ---------------------------

#[test]
fn trailing_dot_normalized() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("accounts.example.com.").is_some());
}

#[test]
fn port_normalized() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("accounts.example.com:443").is_some());
}

#[test]
fn case_normalized() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("ACCOUNTS.EXAMPLE.COM").is_some());
}

// -- subdomain-of-alias match for email domains ---------------------------

#[test]
fn email_domain_subdomain_of_alias() {
    let aliases = vec!["example.com".to_string()];
    assert!(DomainRegistry::alias_matches(
        "no-reply@mail.example.com",
        &aliases
    ));
}

#[test]
fn email_domain_equals_alias() {
    let aliases = vec!["example.com".to_string()];
    assert!(DomainRegistry::alias_matches(
        "noreply@example.com",
        &aliases
    ));
}

#[test]
fn email_domain_not_subdomain_of_alias() {
    let aliases = vec!["example.com".to_string()];
    assert!(!DomainRegistry::alias_matches(
        "noreply@other.com",
        &aliases
    ));
}

#[test]
fn email_domain_rejects_lookalike_domain() {
    // noreply@evil-example.com must not match alias example.com
    let aliases = vec!["example.com".to_string()];
    assert!(!DomainRegistry::alias_matches(
        "noreply@evil-example.com",
        &aliases
    ));
}

#[test]
fn email_domain_rejects_alias_in_local_part() {
    // evil-example@attacker.com must not match alias "example"
    let aliases = vec!["example".to_string()];
    assert!(!DomainRegistry::alias_matches(
        "evil-example@attacker.com",
        &aliases
    ));
}

// -- broad alias rejection ------------------------------------------------

#[test]
fn load_rejects_code_alias() {
    let toml = r#"[domains]
"x.com" = ["code"]
"#;
    let err = DomainRegistry::load(toml, &cfg()).unwrap_err();
    assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
}

#[test]
fn load_rejects_login_alias() {
    let toml = r#"[domains]
"x.com" = ["login"]
"#;
    let err = DomainRegistry::load(toml, &cfg()).unwrap_err();
    assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
}

#[test]
fn load_rejects_verify_alias() {
    let toml = r#"[domains]
"x.com" = ["verify"]
"#;
    let err = DomainRegistry::load(toml, &cfg()).unwrap_err();
    assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
}

// -- non-email sender matching --------------------------------------------

#[test]
fn sender_whole_word_match() {
    let aliases = vec!["example".to_string()];
    assert!(DomainRegistry::alias_matches("Example Security", &aliases));
}

#[test]
fn sender_whole_word_not_prefix() {
    let aliases = vec!["example".to_string()];
    assert!(!DomainRegistry::alias_matches("NotExample", &aliases));
}

#[test]
fn sender_whole_word_not_suffix() {
    let aliases = vec!["example".to_string()];
    assert!(!DomainRegistry::alias_matches("Example2", &aliases));
}

#[test]
fn sender_whole_word_not_embedded() {
    let aliases = vec!["example".to_string()];
    assert!(!DomainRegistry::alias_matches("myexample", &aliases));
}

#[test]
fn sender_multi_word_alias_with_spaces() {
    let aliases = vec!["example inc".to_string()];
    assert!(DomainRegistry::alias_matches("Example Inc", &aliases));
}

#[test]
fn sender_no_match_unrelated() {
    let aliases = vec!["example".to_string()];
    assert!(!DomainRegistry::alias_matches(
        "Totally Unrelated",
        &aliases
    ));
}

#[test]
fn sender_hyphen_separated_matches() {
    // "Example-Security" has hyphens as non-alnum boundaries; alias "example" is a whole word
    let aliases = vec!["example".to_string()];
    assert!(DomainRegistry::alias_matches("Example-Security", &aliases));
}

#[test]
fn sender_multibyte_no_panic() {
    let aliases = vec!["example".to_string()];
    // CJK bytes are non-alnum, so "example" is a whole-word match
    assert!(DomainRegistry::alias_matches("你好example世界", &aliases));
    // Alias not present — no panic, no match
    assert!(!DomainRegistry::alias_matches("你好 世界", &aliases));
}

#[test]
fn sender_multibyte_alias_no_panic() {
    let aliases = vec!["例".to_string()];
    // First candidate sits inside "Payment" — boundary fails, advance
    // must step over the multi-byte alias head without panicking
    assert!(!DomainRegistry::alias_matches("Payment例", &aliases));
}

#[test]
fn sender_multibyte_alias_bounded_match() {
    let aliases = vec!["例".to_string()];
    // The alias stands alone on non-alnum boundaries — whole-word match
    assert!(DomainRegistry::alias_matches("例 Security", &aliases));
}

// -- empty / edge cases ---------------------------------------------------

#[test]
fn empty_registry_loads_and_fails_closed() {
    let toml = r#"[domains]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("anything.com").is_none());
}

#[test]
fn empty_aliases_rejected() {
    let toml = r#"[domains]
"x.com" = []
"#;
    let err = DomainRegistry::load(toml, &cfg()).unwrap_err();
    assert!(matches!(err, RegistryError::InvalidShape { .. }));
}

#[test]
fn load_rejects_non_string_alias_in_array() {
    // TOML mixed-type arrays parse; the string cast fails at validation.
    let toml = r#"[domains]
"x.com" = ["Example", 5]
"#;
    let err = DomainRegistry::load(toml, &cfg()).unwrap_err();
    assert!(matches!(err, RegistryError::InvalidShape { .. }));
}

#[test]
fn unknown_domain_is_none() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("unknown.com").is_none());
}

#[test]
fn empty_domain_is_none() {
    let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
    let reg = DomainRegistry::load(toml, &cfg()).unwrap();
    assert!(reg.lookup("").is_none());
}
