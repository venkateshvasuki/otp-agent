#![forbid(unsafe_code)]

//! CLI argument parsing for the otp-host binary.
//! Supports `otp-host get --domain <HOST> --source messages`.
//! Mail and `all` sources arrive in a later ticket.

use clap::{Args, Parser, Subcommand};
use otp_core::engine;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RetrievalOutcome};
use otp_readers::messages;

/// Default path to the Messages chat.db.
const DEFAULT_DB_PATH: &str = "~/Library/Messages/chat.db";

/// Default path to the domain registry JSON file.
const DEFAULT_REGISTRY_PATH: &str = "domains.json";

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
}

#[derive(Debug, Args)]
pub struct GetArgs {
    /// Hostname to match against the domain registry.
    #[arg(long, value_name = "HOST")]
    pub domain: String,

    /// OTP source to query. Only "messages" is supported in this phase.
    #[arg(long, value_name = "SOURCE", default_value = "messages")]
    pub source: String,

    /// Maximum age of messages to consider, in seconds.
    #[arg(long, value_name = "SECONDS", default_value = "180")]
    pub max_age_seconds: u64,

    /// Path to chat.db.
    #[arg(long, value_name = "PATH", default_value = DEFAULT_DB_PATH)]
    pub db_path: String,

    /// Path to the domain registry JSON file.
    #[arg(long, value_name = "PATH", default_value = DEFAULT_REGISTRY_PATH)]
    pub registry: String,

    /// Enable debug output on stderr (code is never printed).
    #[arg(long, default_value_t = false)]
    pub debug: bool,
}

/// Execute the `get` command: load registry, query source, run engine, return outcome.
pub fn execute_get(args: &GetArgs) -> RetrievalOutcome {
    if args.source != "messages" {
        return RetrievalOutcome {
            ok: false,
            code: None,
            source: None,
            message: otp_core::error::OtpError::InvalidRequest
                .message()
                .to_string(),
        };
    }

    let db_path = expand_path(&args.db_path);

    let registry = match std::fs::read_to_string(&args.registry) {
        Ok(json) => match DomainRegistry::load(&json) {
            Ok(r) => r,
            Err(_) => {
                return RetrievalOutcome {
                    ok: false,
                    code: None,
                    source: None,
                    message: otp_core::error::OtpError::InvalidRequest
                        .message()
                        .to_string(),
                };
            }
        },
        Err(_) => {
            return RetrievalOutcome {
                ok: false,
                code: None,
                source: None,
                message: otp_core::error::OtpError::AccessDenied
                    .message()
                    .to_string(),
            };
        }
    };

    let msgs = match messages::query_messages(&db_path, args.max_age_seconds) {
        Ok(v) => v,
        Err(e) => {
            return RetrievalOutcome {
                ok: false,
                code: None,
                source: None,
                message: e.message().to_string(),
            };
        }
    };

    let req = OtpRequest {
        action: "get_otp".to_string(),
        domain: args.domain.clone(),
        max_age_seconds: args.max_age_seconds,
        wait_seconds: 0,
        delivery_hint: None,
    };

    engine::retrieve(&registry, &req, &msgs)
}

/// Expand a leading `~` to the user's home directory.
fn expand_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('~') {
        if let Ok(home) = std::env::var("HOME") {
            return home + rest;
        }
    }
    path.to_string()
}
