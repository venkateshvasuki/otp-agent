#![forbid(unsafe_code)]

//! TOML configuration with committed defaults and optional user override.

use rustix::process::geteuid;
use serde::Deserialize;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

/// Default string value for the committed config path.
const COMMITTED_CONFIG: &str = include_str!("../../../config.toml");

/// Errors from checked reads of user-owned trust files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustedFileError {
    /// File is missing.
    NotFound,
    /// File permissions deny reading.
    PermissionDenied,
    /// File is larger than the configured byte cap.
    TooLarge,
    /// File is not a regular user-owned non-writable file.
    Unsafe,
    /// Other I/O failure.
    Io(String),
}

impl std::fmt::Display for TrustedFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrustedFileError::NotFound => write!(f, "file not found"),
            TrustedFileError::PermissionDenied => write!(f, "permission denied"),
            TrustedFileError::TooLarge => write!(f, "file exceeds configured size cap"),
            TrustedFileError::Unsafe => write!(f, "file is not a safe user-owned file"),
            TrustedFileError::Io(msg) => write!(f, "I/O error: {msg}"),
        }
    }
}

/// Read a user-owned local trust file with ownership, mode and size checks.
pub fn read_trusted_file(path: &Path, max_bytes: u64) -> Result<String, TrustedFileError> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => TrustedFileError::NotFound,
        std::io::ErrorKind::PermissionDenied => TrustedFileError::PermissionDenied,
        _ => TrustedFileError::Io(e.to_string()),
    })?;
    if !meta.is_file() {
        return Err(TrustedFileError::Unsafe);
    }
    let owner_uid = geteuid().as_raw();
    check_trusted_meta(&meta, owner_uid, max_bytes)?;

    let file = std::fs::File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => TrustedFileError::PermissionDenied,
        _ => TrustedFileError::Io(e.to_string()),
    })?;
    let mut text = String::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => TrustedFileError::PermissionDenied,
            _ => TrustedFileError::Io(e.to_string()),
        })?;
    if text.len() as u64 > max_bytes {
        return Err(TrustedFileError::TooLarge);
    }
    Ok(text)
}

fn check_trusted_meta(
    meta: &std::fs::Metadata,
    owner_uid: u32,
    max_bytes: u64,
) -> Result<(), TrustedFileError> {
    if meta.uid() != owner_uid {
        return Err(TrustedFileError::Unsafe);
    }
    if meta.permissions().mode() & 0o022 != 0 {
        return Err(TrustedFileError::Unsafe);
    }
    if meta.len() > max_bytes {
        return Err(TrustedFileError::TooLarge);
    }
    Ok(())
}

/// Fully resolved OTP agent configuration.
///
/// Every field has a committed default in `config.toml`; the user override
/// file replaces fields it sets.  Behavior, keys and semantics are
/// design-stable: only docs may change here without a design decision.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Substrings that mark a message as likely to contain an OTP.
    #[serde(default)]
    pub otp_keywords: Vec<String>,
    /// Substrings that disqualify a candidate line.
    #[serde(default)]
    pub non_otp_terms: Vec<String>,
    /// 2FA context markers that disqualify a candidate line.
    #[serde(default)]
    pub non_otp_types: Vec<String>,
    /// Currency symbols stripped before number extraction.
    #[serde(default)]
    pub currency_symbols: Vec<String>,
    /// Currency codes stripped before number extraction.
    #[serde(default)]
    pub currency_codes: Vec<String>,
    /// Bytes of context kept around a candidate line.
    #[serde(default)]
    pub context_window_bytes: usize,
    /// Sender aliases too broad to match a domain alone.
    #[serde(default)]
    pub broad_aliases: Vec<String>,
    /// Maximum chat.db rows read per query.
    #[serde(default)]
    pub messages_limit: i64,
    /// Seconds-vs-nanoseconds magnitude threshold for timestamp repair.
    #[serde(default)]
    pub ns_threshold: i64,
    /// Maximum Native Messaging frame size, in bytes.
    #[serde(default)]
    pub max_frame_size: u32,
    /// Native Messaging read/write deadline, in milliseconds.
    #[serde(default = "default_native_timeout_ms")]
    pub native_timeout_ms: u64,
    #[serde(default = "default_extension_wait_seconds")]
    pub extension_wait_seconds: u64,
    /// Upper bound on any retrieval's max age, in seconds.
    #[serde(default = "default_server_max_age_seconds")]
    pub server_max_age_seconds: u64,
    /// Upper bound on any retrieval's wait window, in seconds.
    #[serde(default = "default_server_max_wait_seconds")]
    pub server_max_wait_seconds: u64,
    /// Status-file age at which menu entries become "unknown", in seconds.
    #[serde(default = "default_status_stale_seconds")]
    pub status_stale_seconds: u64,
    /// Menu-bar probe refresh interval, in seconds.
    #[serde(default = "default_menubar_refresh_secs")]
    pub menubar_refresh_secs: u64,
    /// Gmail API request deadline, in seconds.
    #[serde(default = "default_gmail_timeout_secs")]
    pub gmail_timeout_secs: u64,
    /// Maximum Gmail message body size accepted, in bytes.
    #[serde(default = "default_gmail_max_body_bytes")]
    pub gmail_max_body_bytes: u64,
    /// Maximum `.emlx` message size accepted, in bytes.
    #[serde(default = "default_mail_max_message_bytes")]
    pub mail_max_message_bytes: u64,
    /// Maximum user config file size accepted, in bytes.
    #[serde(default = "default_config_max_bytes")]
    pub config_max_bytes: u64,
    /// Maximum domain registry file size accepted, in bytes.
    #[serde(default = "default_registry_max_bytes")]
    pub registry_max_bytes: u64,
    /// Maximum Gmail OAuth token file size accepted, in bytes.
    #[serde(default = "default_gmail_token_max_bytes")]
    pub gmail_token_max_bytes: u64,
    /// First retry backoff step, in seconds.
    #[serde(default = "default_retry_initial_backoff_secs")]
    pub retry_initial_backoff_secs: u64,
    /// Default max message age when a request omits one, in seconds.
    #[serde(default = "default_default_max_age_seconds")]
    pub default_max_age_seconds: u64,
    /// chat.db path used when a caller does not pass one.
    #[serde(default)]
    pub default_db_path: String,
    /// Mail store root used when a caller does not pass one.
    #[serde(default)]
    pub default_mail_path: String,
    /// Domain registry path used when a caller does not pass one.
    #[serde(default)]
    pub default_registry_path: String,
    /// Gmail OAuth token path used when a caller does not pass one.
    #[serde(default)]
    pub default_gmail_token_path: String,
    #[serde(default)]
    pub default_status_path: String,
}

fn default_native_timeout_ms() -> u64 {
    30_000
}

fn default_extension_wait_seconds() -> u64 {
    15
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

fn default_config_max_bytes() -> u64 {
    1_048_576
}

fn default_registry_max_bytes() -> u64 {
    1_048_576
}

fn default_gmail_token_max_bytes() -> u64 {
    4_096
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

    /// Load config from the path passed on the command line.
    ///
    /// The file is read and parsed as-is; values are not merged with
    /// committed defaults. Paths in the file are used literally.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = read_trusted_file(path, default_config_max_bytes())
            .map_err(|e| ConfigError::Io(format!("{}: {e}", path.display())))?;
        toml::from_str(&text)
            .map_err(|e| ConfigError::Malformed(format!("{}: {e}", path.display())))
    }
}

/// Errors that can occur while loading configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A user-owned file could not be read (missing dir, permissions, size).
    Io(String),
    /// A user-owned file was present but not valid TOML.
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
    fn trusted_meta_rejects_wrong_owner_and_oversize() {
        use std::os::unix::fs::PermissionsExt;
        let path =
            std::env::temp_dir().join(format!("otp_trusted_meta_{}.tmp", std::process::id()));
        std::fs::write(&path, b"abcd").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        let owner = meta.uid();
        assert!(check_trusted_meta(&meta, owner, 100).is_ok());
        assert!(matches!(
            check_trusted_meta(&meta, owner.wrapping_add(1), 100),
            Err(TrustedFileError::Unsafe)
        ));
        assert!(matches!(
            check_trusted_meta(&meta, owner, 1),
            Err(TrustedFileError::TooLarge)
        ));
        let _ = std::fs::remove_file(&path);
    }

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
        assert_eq!(cfg.extension_wait_seconds, 15);
        assert!(cfg.default_status_path.contains("status.json"));
        assert_eq!(cfg.server_max_age_seconds, 86_400);
        assert_eq!(cfg.server_max_wait_seconds, 300);
        assert_eq!(cfg.status_stale_seconds, 30);
        assert_eq!(cfg.menubar_refresh_secs, 3);
        assert_eq!(cfg.gmail_timeout_secs, 10);
        assert_eq!(cfg.gmail_max_body_bytes, 10 * 1024 * 1024);
        assert_eq!(cfg.mail_max_message_bytes, 10 * 1024 * 1024);
        assert_eq!(cfg.config_max_bytes, 1_048_576);
        assert_eq!(cfg.registry_max_bytes, 1_048_576);
        assert_eq!(cfg.gmail_token_max_bytes, 4_096);
        assert_eq!(cfg.retry_initial_backoff_secs, 1);
        assert_eq!(cfg.default_max_age_seconds, 180);
        assert!(cfg.default_db_path.contains("chat.db"));
        assert!(cfg.default_mail_path.contains("Mail"));
        assert!(cfg.default_registry_path.contains("domains.toml"));
        assert!(cfg.default_gmail_token_path.contains("gmail.token"));
    }
}
