#![forbid(unsafe_code)]

//! CLI argument parsing for the otp-host binary.
//! Supports `otp-host get --domain <HOST> --source messages|mail|all`.

use clap::{Args, Parser, Subcommand};
use otp_core::config::Config;
use otp_core::engine;
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RawMessage, RetrievalOutcome};
use otp_readers::{mail, messages};
use std::io;

/// CLI entry point for `otp-host`.
#[derive(Debug, Parser)]
#[command(name = "otp-host", version, about = "Local-first OTP retrieval agent")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// CLI subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Retrieve an OTP for the given domain and print the result as JSON.
    Get(GetArgs),
    /// Validate or inspect the domain registry.
    Registry(RegistryArgs),
}

/// Arguments for the `registry` subcommand.
#[derive(Debug, Args)]
pub struct RegistryArgs {
    #[command(subcommand)]
    pub action: RegistryAction,
}

/// Registry sub-subcommands.
#[derive(Debug, Subcommand)]
pub enum RegistryAction {
    /// Validate a domain registry file and report errors with line numbers.
    Validate(ValidateArgs),
}

/// Arguments for the `registry validate` subcommand.
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Path to the domain registry file (TOML).
    #[arg(value_name = "PATH")]
    pub path: String,
}

/// Arguments for the `get` subcommand.
#[derive(Debug, Args)]
pub struct GetArgs {
    /// Hostname to match against the domain registry.
    #[arg(long, value_name = "HOST")]
    pub domain: String,

    /// OTP source to query: "messages", "mail", or "all" (both concurrently).
    #[arg(long, value_name = "SOURCE", default_value = "all")]
    pub source: String,

    /// Maximum age of messages to consider, in seconds.
    #[arg(long, value_name = "SECONDS", default_value = "180")]
    pub max_age_seconds: u64,

    /// Path to chat.db (defaults to the config value or ~/Library/Messages/chat.db).
    #[arg(long, value_name = "PATH")]
    pub db_path: Option<String>,

    /// Path to the Mail store root (defaults to the config value or ~/Library/Mail).
    #[arg(long, value_name = "PATH")]
    pub mail_path: Option<String>,

    /// Path to the domain registry TOML file (defaults to the config value or ~/.config/otp-agent/domains.toml).
    #[arg(long, value_name = "PATH")]
    pub registry: Option<String>,

    /// Enable debug output on stderr (code is never printed).
    #[arg(long, default_value_t = false)]
    pub debug: bool,
}

/// Build a failure outcome for a given error variant.
fn failure(err: OtpError) -> RetrievalOutcome {
    RetrievalOutcome {
        ok: false,
        code: None,
        source: None,
        message: err.message().to_string(),
    }
}

/// Execute the `get` command: load registry, query sources, merge, run engine.
pub fn execute_get(args: &GetArgs, cfg: &Config) -> RetrievalOutcome {
    let registry_path = expand_path(
        args.registry
            .as_deref()
            .unwrap_or(&cfg.default_registry_path),
    );

    let registry = match load_registry_file(&registry_path, cfg) {
        Ok(r) => r,
        Err(e) => return failure(e),
    };

    let merged = match collect_msgs(args, cfg) {
        Ok(v) => v,
        Err(e) => return failure(e),
    };

    let req = OtpRequest {
        action: "get_otp".to_string(),
        domain: args.domain.clone(),
        max_age_seconds: args.max_age_seconds,
        wait_seconds: 0,
        delivery_hint: None,
    };

    engine::retrieve(&registry, &req, &merged, cfg)
}

/// Query the configured sources concurrently and merge results.
///
/// For `--source all`, both readers run; if one fails, the other's results
/// are used (degradation).  Only returns an error when both sources fail or
/// the requested single source fails.
fn collect_msgs(args: &GetArgs, cfg: &Config) -> Result<Vec<RawMessage>, OtpError> {
    let max_age_seconds = args.max_age_seconds;
    match args.source.as_str() {
        "messages" => {
            let db = expand_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            messages::query_messages(&db, max_age_seconds, cfg)
        }
        "mail" => {
            let mail = expand_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));
            mail::query_mail(&mail, max_age_seconds)
        }
        "all" => {
            let db = expand_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            let mail = expand_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));

            std::thread::scope(|s| {
                let h_msgs = s.spawn(|| messages::query_messages(&db, max_age_seconds, cfg));
                let h_mail = s.spawn(|| mail::query_mail(&mail, max_age_seconds));

                let res_msgs = match h_msgs.join() {
                    Ok(r) => r,
                    Err(_) => Err(OtpError::MessagesDbUnavailable),
                };
                let res_mail = match h_mail.join() {
                    Ok(r) => r,
                    Err(_) => Err(OtpError::MailUnavailable),
                };

                match (res_msgs, res_mail) {
                    (Ok(ms), Ok(ml)) => Ok(ms.into_iter().chain(ml).collect()),
                    (Ok(ms), Err(_)) => Ok(ms),
                    (Err(_), Ok(ml)) => Ok(ml),
                    (Err(_), Err(_)) => Err(OtpError::MessagesDbUnavailable),
                }
            })
        }
        _ => Err(OtpError::InvalidRequest),
    }
}

/// Read and parse the registry file, mapping IO errors to catalog strings.
fn load_registry_file(path: &str, cfg: &Config) -> Result<DomainRegistry, OtpError> {
    let toml_str = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => OtpError::AccessDenied,
        _ => OtpError::InvalidRequest,
    })?;

    DomainRegistry::load(&toml_str, cfg).map_err(|_| OtpError::InvalidRequest)
}

/// Execute the `registry validate` command: load and validate a registry file,
/// printing errors with line numbers to stderr.
pub fn execute_validate(args: &ValidateArgs, cfg: &Config) -> Result<(), String> {
    let path = expand_path(&args.path);

    let toml_str =
        std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path))?;

    match DomainRegistry::load(&toml_str, cfg) {
        Ok(reg) => {
            let domain_count = reg.len();
            eprintln!("registry at {path} is valid ({domain_count} domain(s))");
            Ok(())
        }
        Err(e) => {
            let msg = e.to_string();
            Err(msg)
        }
    }
}

/// Expand a leading `~/` to the user's home directory.
fn expand_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return home + "/" + rest;
        }
    }
    if path.starts_with('~') {
        if let Ok(home) = std::env::var("HOME") {
            if let Some(rest) = path.strip_prefix('~') {
                return home + rest;
            }
        }
    }
    path.to_string()
}
