#![forbid(unsafe_code)]

//! CLI argument parsing for the otp-host binary.
//! Supports `otp-host get --domain <HOST> --source messages|mail|gmail|all`.

use clap::{Args, Parser, Subcommand, ValueEnum};
use otp_core::config::{read_trusted_file, Config, TrustedFileError};
use otp_core::engine::{self, SourceReader};
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{Action, OtpRequest, RetrievalOutcome};
use otp_readers::gmail::GmailReader;
use otp_readers::mail::MailReader;
use otp_readers::messages::MessagesReader;
use std::path::{Path, PathBuf};
use strum::{Display, EnumString};

/// True when `domain` looks like a DNS hostname (no scheme, path or whitespace).
pub(crate) fn valid_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > 253 {
        return false;
    }
    let trimmed = domain.strip_suffix('.').unwrap_or(domain);
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    })
}

fn map_trusted_error(e: TrustedFileError) -> OtpError {
    match e {
        TrustedFileError::PermissionDenied | TrustedFileError::Unsafe => OtpError::AccessDenied,
        TrustedFileError::NotFound | TrustedFileError::TooLarge | TrustedFileError::Io(_) => {
            OtpError::InvalidRequest
        }
    }
}

/// CLI entry point for `otp-host`.
#[derive(Debug, Parser)]
#[command(name = "otp-host", version, about = "Local-first OTP retrieval agent")]
pub struct Cli {
    /// Path to the config file; `~/` is resolved with `home_dir`.
    /// Defaults to `./config.toml`; installed hosts pass an absolute path.
    #[arg(
        short,
        long,
        global = true,
        value_name = "PATH",
        default_value = "config.toml"
    )]
    pub config: PathBuf,

    /// Run the Native Messaging stdio host.
    #[arg(long)]
    pub native: bool,

    /// Chrome passes the origin; parsed only so native mode accepts Chrome argv.
    #[arg(value_name = "ORIGIN")]
    pub origin: Option<String>,

    /// The parsed subcommand.
    #[command(subcommand)]
    pub command: Option<Command>,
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
    /// The parsed registry sub-subcommand.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Display, EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum SourceFilter {
    /// Only the chat.db reader.
    Messages,
    /// Only the Apple Mail reader.
    Mail,
    /// Only the Gmail API reader.
    Gmail,
    /// All three readers, merged by the engine.
    All,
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

    /// Maximum age of messages to consider, in seconds. Defaults to the
    /// configured default_max_age_seconds when omitted.
    #[arg(long, value_name = "SECONDS")]
    pub max_age_seconds: Option<u64>,

    /// Path to chat.db (defaults to the config value).
    #[arg(long, value_name = "PATH")]
    pub db_path: Option<String>,

    /// Path to the Mail store root (defaults to the config value).
    #[arg(long, value_name = "PATH")]
    pub mail_path: Option<String>,

    /// Path to the Gmail OAuth token file (defaults to the config value).
    #[arg(long, value_name = "PATH")]
    pub gmail_token: Option<String>,

    /// Path to the domain registry TOML file (defaults to the config value).
    #[arg(long, value_name = "PATH")]
    pub registry: Option<String>,

    /// Enable debug output on stderr (code is never printed).
    #[arg(long, default_value_t = false)]
    pub debug: bool,
}

/// Execute the `get` command: load registry, query sources, merge, run engine.
pub fn execute_get(args: &GetArgs, cfg: &Config) -> RetrievalOutcome {
    if !valid_domain(&args.domain) {
        return RetrievalOutcome::failure(OtpError::InvalidDomain);
    }

    let registry_path = cfg.resolve_path(
        args.registry
            .as_deref()
            .unwrap_or(&cfg.default_registry_path),
    );

    let registry = match load_registry_file(&registry_path, cfg) {
        Ok(r) => r,
        Err(e) => return RetrievalOutcome::failure(e),
    };

    let token_path = cfg.resolve_path(
        args.gmail_token
            .as_deref()
            .unwrap_or(&cfg.default_gmail_token_path),
    );

    let readers: Vec<Box<dyn SourceReader>> = match args.source {
        SourceFilter::Messages => {
            let db = cfg.resolve_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            vec![Box::new(MessagesReader::new(
                db.to_string_lossy().into_owned(),
                cfg.clone(),
            ))]
        }
        SourceFilter::Mail => {
            let mail =
                cfg.resolve_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));
            vec![Box::new(MailReader::new(
                mail.to_string_lossy().into_owned(),
                cfg.mail_max_message_bytes,
            ))]
        }
        SourceFilter::Gmail => {
            vec![Box::new(GmailReader::new(
                token_path.to_string_lossy().into_owned(),
                cfg.clone(),
            ))]
        }
        SourceFilter::All => {
            let db = cfg.resolve_path(args.db_path.as_deref().unwrap_or(&cfg.default_db_path));
            let mail =
                cfg.resolve_path(args.mail_path.as_deref().unwrap_or(&cfg.default_mail_path));
            vec![
                Box::new(MessagesReader::new(
                    db.to_string_lossy().into_owned(),
                    cfg.clone(),
                )) as Box<dyn SourceReader>,
                Box::new(MailReader::new(
                    mail.to_string_lossy().into_owned(),
                    cfg.mail_max_message_bytes,
                )) as Box<dyn SourceReader>,
                Box::new(GmailReader::new(
                    token_path.to_string_lossy().into_owned(),
                    cfg.clone(),
                )) as Box<dyn SourceReader>,
            ]
        }
    };

    let max_age = args
        .max_age_seconds
        .unwrap_or(cfg.default_max_age_seconds)
        .min(cfg.server_max_age_seconds);
    let req = OtpRequest {
        action: Action::GetOtp,
        domain: args.domain.clone(),
        max_age_seconds: Some(max_age),
        wait_seconds: 0,
    };
    // An omitted window is resolved by the engine from config.

    let reader_refs: Vec<&dyn SourceReader> = readers.iter().map(|r| r.as_ref()).collect();
    engine::retrieve(&registry, &req, &reader_refs, cfg)
}

/// Read and parse the registry file, mapping IO errors to catalog strings.
fn load_registry_file(path: &Path, cfg: &Config) -> Result<DomainRegistry, OtpError> {
    let toml_str = read_trusted_file(path, cfg.registry_max_bytes).map_err(map_trusted_error)?;

    DomainRegistry::load(&toml_str, cfg).map_err(|_| OtpError::InvalidRequest)
}

/// Execute the `registry validate` command: load and validate a registry file,
/// printing errors with line numbers to stderr.
pub fn execute_validate(args: &ValidateArgs, cfg: &Config) -> Result<(), String> {
    let path = cfg.resolve_path(&args.path);

    let toml_str = read_trusted_file(&path, cfg.registry_max_bytes)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

    match DomainRegistry::load(&toml_str, cfg) {
        Ok(reg) => {
            let domain_count = reg.len();
            eprintln!(
                "registry at {} is valid ({domain_count} domain(s))",
                path.display()
            );
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_filter_display_matches_clap_values() {
        for variant in SourceFilter::value_variants() {
            let possible = variant
                .to_possible_value()
                .expect("variant has a clap value");
            assert_eq!(variant.to_string(), possible.get_name());
        }
    }

    #[test]
    fn native_cli_parses_config_before_origin() {
        let args = Cli::try_parse_from([
            "otp-agent-host",
            "--config",
            "/tmp/otp-config.toml",
            "--native",
            "chrome-extension://abcdef/",
        ])
        .expect("native args parse");
        assert!(args.native);
        assert_eq!(args.config, PathBuf::from("/tmp/otp-config.toml"));
        assert_eq!(args.origin.as_deref(), Some("chrome-extension://abcdef/"));
    }

    #[test]
    fn config_is_global_before_and_after_subcommand() {
        let args = Cli::try_parse_from([
            "otp-agent-host",
            "--config",
            "/tmp/first.toml",
            "get",
            "--domain",
            "example.com",
        ])
        .expect("config before subcommand parses");
        assert_eq!(args.config, PathBuf::from("/tmp/first.toml"));
        assert!(args.origin.is_none());
        assert!(matches!(args.command, Some(Command::Get(_))));

        let args = Cli::try_parse_from([
            "otp-agent-host",
            "registry",
            "validate",
            "/tmp/domains.toml",
            "-c",
            "/tmp/second.toml",
        ])
        .expect("config after subcommand parses");
        assert_eq!(args.config, PathBuf::from("/tmp/second.toml"));
        assert!(args.origin.is_none());
        assert!(matches!(
            args.command,
            Some(Command::Registry(RegistryArgs {
                action: RegistryAction::Validate(_)
            }))
        ));
    }
}
