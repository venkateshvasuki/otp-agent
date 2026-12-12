use otp_core::config::Config;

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
    assert!(cfg.default_registry_path.contains("domains.json"));
}

#[test]
fn user_override_toml_changes_value() {
    let fake_home = std::env::temp_dir().join("otp-test-override");
    let _ = std::fs::remove_dir_all(&fake_home);
    // Use a sequential suffix to avoid HOME races with other tests.
    let user_config = fake_home
        .join(".config")
        .join("otp-agent")
        .join("config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();

    let user_toml = r#"
messages_limit = 200
context_window_bytes = 40
otp_keywords = ["otp", "code"]
"#;
    std::fs::write(&user_config, user_toml).unwrap();

    // Set HOME before each load; restore after.
    let old_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", &fake_home);
    let result = Config::load();
    if let Some(h) = old_home {
        std::env::set_var("HOME", h);
    } else {
        std::env::remove_var("HOME");
    }

    let cfg = result.unwrap();
    assert_eq!(cfg.messages_limit, 200);
    assert_eq!(cfg.context_window_bytes, 40);
    assert_eq!(cfg.otp_keywords, vec!["otp", "code"]);
    assert_eq!(cfg.non_otp_terms.len(), 8);

    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn malformed_config_fails_closed() {
    let fake_home = std::env::temp_dir().join("otp-test-malformed2");
    let _ = std::fs::remove_dir_all(&fake_home);

    let user_config = fake_home
        .join(".config")
        .join("otp-agent")
        .join("config.toml");
    std::fs::create_dir_all(user_config.parent().unwrap()).unwrap();

    let malformed = "not valid toml [][[}";
    std::fs::write(&user_config, malformed).unwrap();

    let old_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", &fake_home);
    let result = Config::load();
    if let Some(h) = old_home {
        std::env::set_var("HOME", h);
    } else {
        std::env::remove_var("HOME");
    }

    assert!(result.is_err(), "malformed config must return an error");

    let _ = std::fs::remove_dir_all(&fake_home);
}

#[test]
fn missing_user_config_loads_defaults() {
    let fake_home = std::env::temp_dir().join("otp-test-no-user2");
    let _ = std::fs::remove_dir_all(&fake_home);
    std::fs::create_dir_all(&fake_home).unwrap();

    let old_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", &fake_home);
    let result = Config::load();
    if let Some(h) = old_home {
        std::env::set_var("HOME", h);
    } else {
        std::env::remove_var("HOME");
    }

    let cfg = result.unwrap();
    assert_eq!(cfg.messages_limit, 50);
    assert_eq!(cfg.context_window_bytes, 20);

    let _ = std::fs::remove_dir_all(&fake_home);
}
