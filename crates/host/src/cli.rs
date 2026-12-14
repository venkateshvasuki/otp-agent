#![forbid(unsafe_code)]

//! CLI argument parsing for the otp-host binary.
//! Supports `otp-host get --domain <HOST> --source messages|mail|gmail|all`.

use clap::{Args, Parser, Subcommand, ValueEnum};
use otp_core::config::Config;
use otp_core::engine::{self, SourceReader};
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{Action, OtpRequest, RetrievalOutcome};
use otp_readers::gmail::GmailReader;
use otp_readers::mail::MailReader;
use otp_readers::messages::MessagesReader;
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

/// The OTP sources the `get` subcommand can query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SourceFilter {
    Messages,
    Mail,
    Gmail,
    All,
}

impl std::fmt::Display for SourceFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            SourceFilter::Messages => "messages",
            SourceFilter::Mail => "mail",
            SourceFilter::Gmail => "gmail",
            SourceFilter::All => "all",
        };
        f.write_str(s)
    }
}

/// Arguments for the `get` subcommand.
#[derive(Debug, Args)]
pub struct GetArgs {
    /// Hostname to match against the domain registry.
    #[arg(long, value_name = "HOST")]
    pub domain: String,

    /// OTP source to query.
    #[arg(long, value_name = "SOURCE", value_enum, default_value_t = SourceFilter::All)]
    pub source: SourceFilter,

    /// Maximum age of messages to consider, in seconds.
    #[arg(long, value_name = "SECONDS", default_value = "180")]
    pub max_age_seconds: u64,

    /// Path to chat.db (defaults to the config value or ~/Library/Messages/chat.db).
    #[arg(long, value_name = "PATH")]
    pub db_path: Option<String>,

    /// Path to the Mail store root (defaults to the config value or ~/Library/Mail).
    #[arg(long, value_name = "PATH")]
    pub mail_path: Option<String>,

    /// Path to the Gmail OAuth token file (defaults to ~/.config/otp-agent/gmail.token).
    #[arg(long, value_name = "PATH")]
    pub gmail_token: Option<String>,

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
        error: Some(err),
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

    let token_path = expand_path(
        args.gmail_token
            .as_deref()
            .unwrap_or(otp_readers::gmail::DEFAULT_TOKEN_PATH),
    );

    let readers: Vec<Box<dyn SourceReader>> = match args.source {
        SourceFilter::Messages => {
            let db = expand_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            vec![Box::new(MessagesReader::new(db, cfg.clone()))]
        }
        SourceFilter::Mail => {
            let mail = expand_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));
            vec![Box::new(MailReader::new(mail))]
        }
        SourceFilter::Gmail => {
            vec![Box::new(GmailReader::new(token_path, cfg.clone()))]
        }
        SourceFilter::All => {
            let db = expand_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            let mail = expand_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));
            vec![
                Box::new(MessagesReader::new(db, cfg.clone())) as Box<dyn SourceReader>,
                Box::new(MailReader::new(mail)) as Box<dyn SourceReader>,
                Box::new(GmailReader::new(token_path, cfg.clone())) as Box<dyn SourceReader>,
            ]
        }
    };

    let req = OtpRequest {
        action: Action::GetOtp,
        domain: args.domain.clone(),
        max_age_seconds: args.max_age_seconds,
        wait_seconds: 0,
    };

    let reader_refs: Vec<&dyn SourceReader> = readers.iter().map(|r| r.as_ref()).collect();
    engine::retrieve(&registry, &req, &reader_refs, cfg)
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
        Err(e) => Err(e.to_string()),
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
