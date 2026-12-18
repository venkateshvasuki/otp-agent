#![forbid(unsafe_code)]

//! Complete TOML configuration loaded from the CLI-provided config file.

use rustix::process::geteuid;
use serde::Deserialize;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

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
    let text =
        std::io::read_to_string(file.take(max_bytes.saturating_add(1))).map_err(|e| {
            match e.kind() {
                std::io::ErrorKind::PermissionDenied => TrustedFileError::PermissionDenied,
                _ => TrustedFileError::Io(e.to_string()),
            }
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

/// Complete OTP agent configuration.
///
/// The config file passed with `--config` must contain every field.
/// `home_dir` expands the `~/` prefix in the other configured paths;
/// no environment variable is read.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// User's home directory, read from config and used for `~/` paths.
    pub home_dir: String,
    /// Substrings that mark a message as likely to contain an OTP.
    pub otp_keywords: Vec<String>,
    /// Substrings that disqualify a candidate line.
    pub non_otp_terms: Vec<String>,
    /// 2FA context markers that disqualify a candidate line.
    pub non_otp_types: Vec<String>,
    /// Currency symbols stripped before number extraction.
    pub currency_symbols: Vec<String>,
    /// Currency codes stripped before number extraction.
    pub currency_codes: Vec<String>,
    /// Bytes of context kept around a candidate line.
    pub context_window_bytes: usize,
    /// Sender aliases too broad to match a domain alone.
    pub broad_aliases: Vec<String>,
    /// Maximum chat.db rows read per query.
    pub messages_limit: i64,
    /// Seconds-vs-nanoseconds magnitude threshold for timestamp repair.
    pub ns_threshold: i64,
    /// Maximum Native Messaging frame size, in bytes.
    pub max_frame_size: u32,
    /// Native Messaging read/write deadline, in milliseconds.
    pub native_timeout_ms: u64,
    /// Extension-facing wait window, in seconds.
    pub extension_wait_seconds: u64,
    /// Upper bound on any retrieval's max age, in seconds.
    pub server_max_age_seconds: u64,
    /// Upper bound on any retrieval's wait window, in seconds.
    pub server_max_wait_seconds: u64,
    /// Status-file age at which menu entries become "unknown", in seconds.
    pub status_stale_seconds: u64,
    /// Menu-bar probe refresh interval, in seconds.
    pub menubar_refresh_secs: u64,
    /// Gmail API request deadline, in seconds.
    pub gmail_timeout_secs: u64,
    /// Maximum Gmail message body size accepted, in bytes.
    pub gmail_max_body_bytes: u64,
    /// Maximum `.emlx` message size accepted, in bytes.
    pub mail_max_message_bytes: u64,
    /// Maximum config file size accepted, in bytes.
    pub config_max_bytes: u64,
    /// Maximum domain registry file size accepted, in bytes.
    pub registry_max_bytes: u64,
    /// Maximum Gmail OAuth token file size accepted, in bytes.
    pub gmail_token_max_bytes: u64,
    /// First retry backoff step, in seconds.
    pub retry_initial_backoff_secs: u64,
    /// Default max message age when a request omits one, in seconds.
    pub default_max_age_seconds: u64,
    /// chat.db path used when a caller does not pass one.
    pub default_db_path: String,
    /// Mail store root used when a caller does not pass one.
    pub default_mail_path: String,
    /// Domain registry path used when a caller does not pass one.
    pub default_registry_path: String,
    /// Gmail OAuth token path used when a caller does not pass one.
    pub default_gmail_token_path: String,
    /// Status file path used by the host and menu-bar app.
    pub default_status_path: String,
}

impl Config {
    /// Resolve a configured path, expanding `~/` with `home_dir`.
    pub fn resolve_path(&self, path: &str) -> PathBuf {
        if path == "~" {
            return PathBuf::from(&self.home_dir);
        }
        match path.strip_prefix("~/") {
            Some(rest) => PathBuf::from(&self.home_dir).join(rest),
            None => PathBuf::from(path),
        }
    }
}

impl Config {
    /// Returns the committed default config, parsed at compile time.
    ///
    /// This is deliberately NOT a `Default` impl because `#[serde(default)]`
    /// on the struct would cause infinite recursion during deserialization.
    #[allow(clippy::should_implement_trait)]
    #[allow(clippy::expect_used)]
    pub fn default() -> Self {
        toml::from_str(COMMITTED_CONFIG).expect("committed config.toml must parse")
    }

    /// Load config from the path passed on the command line.
    ///
    /// The file is read and parsed as-is; no field merge is performed.
    /// `~/` in configured paths is expanded with the config's `home_dir`.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = read_trusted_file(path, Config::default().config_max_bytes)
            .map_err(|e| ConfigError::Io(format!("{}: {e}", path.display())))?;
        let cfg: Config = toml::from_str(&text)
            .map_err(|e| ConfigError::Malformed(format!("{}: {e}", path.display())))?;

        if cfg.home_dir.is_empty() || !PathBuf::from(&cfg.home_dir).is_absolute() {
            return Err(ConfigError::Malformed(format!(
                "{}: home_dir must be an absolute path",
                path.display()
            )));
        }

        Ok(cfg)
    }
}

/// Errors that can occur while loading configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A config file could not be read, was unsafe, or was too large.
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
