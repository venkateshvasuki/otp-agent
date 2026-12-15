use otp_core::config::{Config, ConfigError};
use std::os::unix::fs::PermissionsExt;

#[test]
fn committed_defaults_load() {
    let cfg = Config::default();
    assert_eq!(cfg.otp_keywords.len(), 7);
    assert_eq!(cfg.non_otp_terms.len(), 8);
    assert_eq!(cfg.currency_symbols.len(), 4);
    assert_eq!(cfg.currency_codes.len(), 3);
    assert_eq!(cfg.context_window_bytes, 20);
    assert_eq!(cfg.broad_aliases.len(), 17);
    assert_eq!(cfg.messages_limit, 50);
    assert_eq!(cfg.ns_threshold, 10_000_000_000);
    assert_eq!(cfg.max_frame_size, 1_048_576);
    assert!(cfg.default_db_path.contains("chat.db"));
    assert!(cfg.default_registry_path.contains("domains.toml"));
}

#[test]
fn user_override_toml_changes_value() {
    let fake_home = std::env::temp_dir().join("otp-test-override");
    let _ = std::fs::remove_dir_all(&fake_home);
    let user_config = fake_home
        .join(".config")
        .join("otp-agent")
        .join("config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();

    let user_toml = r#"
messages_limit = 200
context_window_bytes = 40
otp_keywords = ["otp", "code"]
gmail_timeout_secs = 20
gmail_max_body_bytes = 2097152
retry_initial_backoff_secs = 2
default_max_age_seconds = 60
menubar_refresh_secs = 5
mail_max_message_bytes = 5242880
default_gmail_token_path = "/tmp/custom-gmail-token"
extension_wait_seconds = 12
default_status_path = "/tmp/custom-status.json"
"#;
    std::fs::write(&user_config, user_toml).unwrap();

    let cfg = Config::load_with_home(&fake_home.to_string_lossy()).unwrap();
    assert_eq!(cfg.messages_limit, 200);
    assert_eq!(cfg.context_window_bytes, 40);
    assert_eq!(cfg.otp_keywords, vec!["otp", "code"]);
    assert_eq!(cfg.non_otp_terms.len(), 8);
    assert_eq!(cfg.gmail_timeout_secs, 20);
    assert_eq!(cfg.gmail_max_body_bytes, 2097152);
    assert_eq!(cfg.retry_initial_backoff_secs, 2);
    assert_eq!(cfg.default_max_age_seconds, 60);
    assert_eq!(cfg.menubar_refresh_secs, 5);
    assert_eq!(cfg.mail_max_message_bytes, 5242880);
    assert_eq!(cfg.default_gmail_token_path, "/tmp/custom-gmail-token");
    assert_eq!(cfg.extension_wait_seconds, 12);
    assert_eq!(cfg.default_status_path, "/tmp/custom-status.json");

    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn group_world_writable_config_is_rejected() {
    let fake_home = std::env::temp_dir().join("otp-test-writable");
    let _ = std::fs::remove_dir_all(&fake_home);
    let user_config = fake_home.join(".config/otp-agent/config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();
    std::fs::write(&user_config, "messages_limit = 77\n").unwrap();

    std::fs::set_permissions(&user_config, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert!(Config::load_with_home(&fake_home.to_string_lossy()).is_err());

    std::fs::set_permissions(&user_config, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        Config::load_with_home(&fake_home.to_string_lossy())
            .unwrap()
            .messages_limit,
        77
    );
    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn oversized_config_is_rejected() {
    let fake_home = std::env::temp_dir().join("otp-test-oversized");
    let _ = std::fs::remove_dir_all(&fake_home);
    let user_config = fake_home.join(".config/otp-agent/config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();
    let big = "#".repeat(Config::default().config_max_bytes as usize + 1);
    std::fs::write(&user_config, big).unwrap();
    assert!(Config::load_with_home(&fake_home.to_string_lossy()).is_err());
    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn malformed_config_fails_closed() {
    let fake_home = std::env::temp_dir().join("otp-test-malformed");
    let _ = std::fs::remove_dir_all(&fake_home);

    let user_config = fake_home
        .join(".config")
        .join("otp-agent")
        .join("config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();

    let malformed = "not valid toml [][[}";
    std::fs::write(&user_config, malformed).unwrap();

    let result = Config::load_with_home(&fake_home.to_string_lossy());
    assert!(
        matches!(result, Err(ConfigError::Malformed(_))),
        "malformed config must return ConfigError::Malformed"
    );

    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn missing_user_config_loads_defaults() {
    let fake_home = std::env::temp_dir().join("otp-test-no-user");
    let _ = std::fs::remove_dir_all(&fake_home);
    std::fs::create_dir_all(&fake_home).unwrap();

    let cfg = Config::load_with_home(&fake_home.to_string_lossy()).unwrap();
    assert_eq!(cfg.messages_limit, 50);
    assert_eq!(cfg.context_window_bytes, 20);

    let _ = std::fs::remove_dir_all(&fake_home);
}
