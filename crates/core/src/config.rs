#![forbid(unsafe_code)]

//! TOML configuration with committed defaults and optional user override.

use serde::Deserialize;

/// Default string value for the committed config path.
const COMMITTED_CONFIG: &str = include_str!("../../../config.toml");

/// Fully resolved OTP agent configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub otp_keywords: Vec<String>,
    #[serde(default)]
    pub non_otp_terms: Vec<String>,
    #[serde(default)]
    pub non_otp_types: Vec<String>,
    #[serde(default)]
    pub currency_symbols: Vec<String>,
    #[serde(default)]
    pub currency_codes: Vec<String>,
    #[serde(default)]
    pub context_window_bytes: usize,
    #[serde(default)]
    pub broad_aliases: Vec<String>,
    #[serde(default)]
    pub messages_limit: i64,
    #[serde(default)]
    pub ns_threshold: i64,
    #[serde(default)]
    pub max_frame_size: u32,
    #[serde(default = "default_native_timeout_ms")]
    pub native_timeout_ms: u64,
    #[serde(default = "default_server_max_age_seconds")]
    pub server_max_age_seconds: u64,
    #[serde(default = "default_server_max_wait_seconds")]
    pub server_max_wait_seconds: u64,
    #[serde(default = "default_status_stale_seconds")]
    pub status_stale_seconds: u64,
    #[serde(default = "default_menubar_refresh_secs")]
    pub menubar_refresh_secs: u64,
    #[serde(default = "default_gmail_timeout_secs")]
    pub gmail_timeout_secs: u64,
    #[serde(default = "default_gmail_max_body_bytes")]
    pub gmail_max_body_bytes: u64,
    #[serde(default = "default_mail_max_message_bytes")]
    pub mail_max_message_bytes: u64,
    #[serde(default = "default_retry_initial_backoff_secs")]
    pub retry_initial_backoff_secs: u64,
    #[serde(default = "default_default_max_age_seconds")]
    pub default_max_age_seconds: u64,
    #[serde(default)]
    pub default_db_path: String,
    #[serde(default)]
    pub default_mail_path: String,
    #[serde(default)]
    pub default_registry_path: String,
    #[serde(default)]
    pub default_gmail_token_path: String,
}

fn default_native_timeout_ms() -> u64 {
    30_000
}

fn default_server_max_age_seconds() -> u64 {
    86_400
}

fn default_status_stale_seconds() -> u64 {
    30
}

fn default_menubar_refresh_secs() -> u64 {
    3
}

fn default_gmail_timeout_secs() -> u64 {
    10
}

fn default_gmail_max_body_bytes() -> u64 {
    10 * 1024 * 1024
}

fn default_mail_max_message_bytes() -> u64 {
    10 * 1024 * 1024
}

fn default_retry_initial_backoff_secs() -> u64 {
    1
}

fn default_default_max_age_seconds() -> u64 {
    180
}

fn default_server_max_wait_seconds() -> u64 {
    300
}

impl Config {
    /// Returns the committed default config, parsed at compile time.
    ///
    /// This is deliberately NOT a `Default` impl because `#[serde(default)]`
    /// on the struct would cause infinite recursion during deserialization.
    #[allow(clippy::should_implement_trait)]
    #[allow(clippy::expect_used)]
    pub fn default() -> Self {
        toml::from_str(COMMITTED_CONFIG).expect("committed config.toml must parse at compile time")
    }

    /// Load config: committed defaults merged with optional user override.
    ///
    /// Reads `$HOME/.config/otp-agent/config.toml` when it exists and merges
    /// field-by-field on top of the committed defaults.  Returns an error
    /// when the user file is present but malformed TOML.
    pub fn load() -> Result<Self, ConfigError> {
        let home = std::env::var("HOME").unwrap_or_default();
        Self::load_with_home(&home)
    }

    /// Load config from an explicit home directory path.
    ///
    /// Reads `{home}/.config/otp-agent/config.toml` when it exists.
    pub fn load_with_home(home: &str) -> Result<Self, ConfigError> {
        let mut cfg = Self::default();

        let user_path = user_config_path_for(home);
        match std::fs::exists(&user_path) {
            Ok(true) => {
                let user_toml = std::fs::read_to_string(&user_path)
                    .map_err(|e| ConfigError::Io(e.to_string()))?;
                let user_cfg: Config = toml::from_str(&user_toml)
                    .map_err(|e| ConfigError::Malformed(format!("{}: {e}", user_path)))?;
                merge(&mut cfg, user_cfg);
            }
            Ok(false) => {}
            Err(e) => return Err(ConfigError::Io(e.to_string())),
        }

        Ok(cfg)
    }
}

fn user_config_path_for(home: &str) -> String {
    format!("{home}/.config/otp-agent/config.toml")
}

/// Merge `user` fields into `base`: user values win when present.
fn merge(base: &mut Config, user: Config) {
    if !user.otp_keywords.is_empty() {
        base.otp_keywords = user.otp_keywords;
    }
    if !user.non_otp_terms.is_empty() {
        base.non_otp_terms = user.non_otp_terms;
    }
    if !user.non_otp_types.is_empty() {
        base.non_otp_types = user.non_otp_types;
    }
    if !user.currency_symbols.is_empty() {
        base.currency_symbols = user.currency_symbols;
    }
    if !user.currency_codes.is_empty() {
        base.currency_codes = user.currency_codes;
    }
    if user.context_window_bytes != 0 {
        base.context_window_bytes = user.context_window_bytes;
    }
    if !user.broad_aliases.is_empty() {
        base.broad_aliases = user.broad_aliases;
    }
    if user.messages_limit != 0 {
        base.messages_limit = user.messages_limit;
    }
    if user.ns_threshold != 0 {
        base.ns_threshold = user.ns_threshold;
    }
    if user.max_frame_size != 0 {
        base.max_frame_size = user.max_frame_size;
    }
    if user.native_timeout_ms != 0 {
        base.native_timeout_ms = user.native_timeout_ms;
    }
    if user.server_max_age_seconds != 0 {
        base.server_max_age_seconds = user.server_max_age_seconds;
    }
    if user.server_max_wait_seconds != 0 {
        base.server_max_wait_seconds = user.server_max_wait_seconds;
    }
    if user.status_stale_seconds != 0 {
        base.status_stale_seconds = user.status_stale_seconds;
    }
    if user.menubar_refresh_secs != 0 {
        base.menubar_refresh_secs = user.menubar_refresh_secs;
    }
    if user.gmail_timeout_secs != 0 {
        base.gmail_timeout_secs = user.gmail_timeout_secs;
    }
    if user.gmail_max_body_bytes != 0 {
        base.gmail_max_body_bytes = user.gmail_max_body_bytes;
    }
    if user.mail_max_message_bytes != 0 {
        base.mail_max_message_bytes = user.mail_max_message_bytes;
    }
    if user.retry_initial_backoff_secs != 0 {
        base.retry_initial_backoff_secs = user.retry_initial_backoff_secs;
    }
    if user.default_max_age_seconds != 0 {
        base.default_max_age_seconds = user.default_max_age_seconds;
    }
    if !user.default_db_path.is_empty() {
        base.default_db_path = user.default_db_path;
    }
    if !user.default_mail_path.is_empty() {
        base.default_mail_path = user.default_mail_path;
    }
    if !user.default_registry_path.is_empty() {
        base.default_registry_path = user.default_registry_path;
    }
    if !user.default_gmail_token_path.is_empty() {
        base.default_gmail_token_path = user.default_gmail_token_path;
    }
}

/// Errors that can occur while loading configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Io(String),
    Malformed(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Io(msg) => write!(f, "config IO error: {msg}"),
            ConfigError::Malformed(msg) => write!(f, "malformed config: {msg}"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_defaults_load() {
        let cfg = Config::default();
        assert_eq!(cfg.otp_keywords.len(), 7);
        assert_eq!(cfg.non_otp_terms.len(), 8);
        assert_eq!(cfg.non_otp_types.len(), 11);
        assert_eq!(cfg.currency_symbols.len(), 4);
        assert_eq!(cfg.currency_codes.len(), 3);
        assert_eq!(cfg.context_window_bytes, 20);
        assert_eq!(cfg.broad_aliases.len(), 17);
        assert_eq!(cfg.messages_limit, 50);
        assert_eq!(cfg.ns_threshold, 10_000_000_000);
        assert_eq!(cfg.max_frame_size, 1_048_576);
        assert_eq!(cfg.native_timeout_ms, 30_000);
        assert_eq!(cfg.server_max_age_seconds, 86_400);
        assert_eq!(cfg.server_max_wait_seconds, 300);
        assert_eq!(cfg.status_stale_seconds, 30);
        assert_eq!(cfg.menubar_refresh_secs, 3);
        assert_eq!(cfg.gmail_timeout_secs, 10);
        assert_eq!(cfg.gmail_max_body_bytes, 10 * 1024 * 1024);
        assert_eq!(cfg.mail_max_message_bytes, 10 * 1024 * 1024);
        assert_eq!(cfg.retry_initial_backoff_secs, 1);
        assert_eq!(cfg.default_max_age_seconds, 180);
        assert!(cfg.default_db_path.contains("chat.db"));
        assert!(cfg.default_mail_path.contains("Mail"));
        assert!(cfg.default_registry_path.contains("domains.toml"));
        assert!(cfg.default_gmail_token_path.contains("gmail.token"));
    }
}
