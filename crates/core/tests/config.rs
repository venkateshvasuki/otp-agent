use otp_core::config::{Config, ConfigError};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const COMPLETE_CONFIG: &str = include_str!("../../../config.toml");

#[test]
fn committed_config_file_loads() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config.toml");
    let cfg = Config::load(Path::new(path)).unwrap();
    assert!(!cfg.home_dir.is_empty());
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
    assert_eq!(
        cfg.resolve_path("~/test"),
        PathBuf::from(&cfg.home_dir).join("test")
    );
    assert_eq!(cfg.resolve_path("~"), PathBuf::from(&cfg.home_dir));
    assert_eq!(cfg.resolve_path("/absolute"), PathBuf::from("/absolute"));
    assert_eq!(cfg.resolve_path("relative"), PathBuf::from("relative"));
    assert_eq!(cfg.resolve_path("~user/test"), PathBuf::from("~user/test"));
}

#[test]
fn complete_config_file_changes_values() {
    let dir = std::env::temp_dir().join("otp-test-config-path");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");

    let user_toml = COMPLETE_CONFIG
        .replace("messages_limit = 50", "messages_limit = 200")
        .replace("context_window_bytes = 20", "context_window_bytes = 40")
        .replace(
            "otp_keywords = [\n    \"otp\",",
            "otp_keywords = [\n    \"code\",\n    \"otp\",",
        )
        .replace("gmail_timeout_secs = 10", "gmail_timeout_secs = 20")
        .replace(
            "gmail_max_body_bytes = 10_485_760",
            "gmail_max_body_bytes = 2097152",
        )
        .replace(
            "retry_initial_backoff_secs = 1",
            "retry_initial_backoff_secs = 2",
        )
        .replace(
            "default_max_age_seconds = 180",
            "default_max_age_seconds = 60",
        )
        .replace("menubar_refresh_secs = 3", "menubar_refresh_secs = 5")
        .replace(
            "mail_max_message_bytes = 10_485_760",
            "mail_max_message_bytes = 5242880",
        )
        .replace(
            "default_gmail_token_path = \"~/.config/otp-agent/gmail.token\"",
            "default_gmail_token_path = \"/tmp/custom-gmail-token\"",
        )
        .replace("extension_wait_seconds = 15", "extension_wait_seconds = 12")
        .replace(
            "default_status_path = \"~/.config/otp-agent/status.json\"",
            "default_status_path = \"/tmp/custom-status.json\"",
        );
    std::fs::write(&config_path, user_toml).unwrap();
    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600)).unwrap();

    let cfg = Config::load(Path::new(&config_path)).unwrap();
    assert_eq!(cfg.messages_limit, 200);
    assert_eq!(cfg.context_window_bytes, 40);
    assert_eq!(cfg.otp_keywords.first(), Some(&"code".to_string()));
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

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_home_dir_is_rejected() {
    for bad_home in ["", "relative/home"] {
        let dir = std::env::temp_dir().join(format!(
            "otp-test-home-{}-{}",
            std::process::id(),
            bad_home.replace('/', "_")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config_path = dir.join("config.toml");
        let bad_config = COMPLETE_CONFIG.replace(
            "home_dir = \"/Users/you\"",
            &format!("home_dir = \"{bad_home}\""),
        );
        std::fs::write(&config_path, bad_config).unwrap();
        std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600)).unwrap();

        let result = Config::load(Path::new(&config_path));
        assert!(
            matches!(result, Err(ConfigError::Malformed(_))),
            "home_dir={bad_home:?} must be rejected"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn partial_config_is_rejected() {
    let dir = std::env::temp_dir().join("otp-test-partial");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    std::fs::write(&config_path, "messages_limit = 77\n").unwrap();

    let result = Config::load(Path::new(&config_path));
    assert!(matches!(result, Err(ConfigError::Malformed(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn group_world_writable_config_is_rejected() {
    let dir = std::env::temp_dir().join("otp-test-writable");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    std::fs::write(&config_path, COMPLETE_CONFIG).unwrap();

    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert!(Config::load(Path::new(&config_path)).is_err());

    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        Config::load(Path::new(&config_path))
            .unwrap()
            .messages_limit,
        50
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn oversized_config_is_rejected() {
    let dir = std::env::temp_dir().join("otp-test-oversized");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");
    let big = "#".repeat(Config::default().config_max_bytes as usize + 1);
    std::fs::write(&config_path, big).unwrap();
    assert!(Config::load(Path::new(&config_path)).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_config_fails_closed() {
    let dir = std::env::temp_dir().join("otp-test-malformed");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir.join("config.toml");

    let malformed = "not valid toml [][[}";
    std::fs::write(&config_path, malformed).unwrap();

    let result = Config::load(Path::new(&config_path));
    assert!(
        matches!(result, Err(ConfigError::Malformed(_))),
        "malformed config must return ConfigError::Malformed"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_config_is_an_error() {
    let result = Config::load(Path::new("/nonexistent/otp-agent/config.toml"));
    assert!(matches!(result, Err(ConfigError::Io(_))));
}
