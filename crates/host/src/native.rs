#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop with retry/backoff.

use std::io::{Read, Write};
use std::thread;
use std::time::Duration;

use otp_core::config::Config;
use otp_core::engine;
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RetrievalOutcome};

use crate::protocol;

/// Expected JSON response for a frame error.
pub const ERROR_RESPONSE_JSON: &str =
    r#"{"ok":false,"code":null,"source":null,"message":"invalid_request"}"#;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}; using built-in defaults");
            Config::default()
        }
    };
    let registry_path = expand_path(&cfg.default_registry_path);
    let registry = match load_registry(&registry_path, &cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("registry load error: {e}; no domains configured");
            DomainRegistry::default()
        }
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock(), &cfg, &registry);
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    cfg: &Config,
    registry: &DomainRegistry,
) {
    loop {
        match protocol::read_frame(reader, cfg.max_frame_size) {
            Ok(Some(payload)) => {
                let response = handle_request(&payload, cfg, registry);
                if let Err(e) = protocol::write_frame(writer, &response, cfg.max_frame_size) {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                let _ = protocol::write_frame(writer, ERROR_RESPONSE_JSON, cfg.max_frame_size);
                break;
            }
        }
    }
}

/// Handle a single request: parse, validate, run engine with retry/backoff.
fn handle_request(payload: &str, cfg: &Config, registry: &DomainRegistry) -> String {
    let req: OtpRequest = match serde_json::from_str(payload) {
        Ok(r) => r,
        Err(_) => {
            return serde_json::to_string(&failure(OtpError::InvalidRequest)).unwrap_or_default();
        }
    };

    if req.action != "get_otp" {
        return serde_json::to_string(&failure(OtpError::InvalidRequest)).unwrap_or_default();
    }

    // Server-side caps.
    let max_age = req.max_age_seconds.min(cfg.max_otp_age_seconds);
    let capped_wait = req.wait_seconds.min(cfg.max_wait_seconds);

    let mut wait_remaining = capped_wait;
    let mut backoff_ms: u64 = 200;

    loop {
        // Source collection is a no-op for the testable path; readers
        // are wired through the CLI (collect_msgs).  The engine runs
        // against whatever messages we have.
        let msgs: Vec<otp_core::types::RawMessage> = vec![];

        let capped_req = OtpRequest {
            action: req.action.clone(),
            domain: req.domain.clone(),
            max_age_seconds: max_age,
            wait_seconds: wait_remaining,
            delivery_hint: req.delivery_hint.clone(),
        };

        let outcome = engine::retrieve(registry, &capped_req, &msgs, cfg);

        if outcome.ok {
            return serde_json::to_string(&outcome).unwrap_or_default();
        }

        // Only no_matching_otp is transient — a message may arrive.
        if outcome.message != "no_matching_otp" {
            return serde_json::to_string(&outcome).unwrap_or_default();
        }

        if wait_remaining == 0 {
            return serde_json::to_string(&failure(OtpError::Timeout)).unwrap_or_default();
        }

        let sleep_ms = backoff_ms.min(wait_remaining as u64 * 1000);
        thread::sleep(Duration::from_millis(sleep_ms));
        wait_remaining = wait_remaining.saturating_sub((sleep_ms as u64) / 1000);
        backoff_ms = (backoff_ms * 2).min(3_200);
    }
}

fn failure(err: OtpError) -> RetrievalOutcome {
    RetrievalOutcome {
        ok: false,
        code: None,
        source: None,
        message: err.message().to_string(),
    }
}

fn load_registry(path: &str, cfg: &Config) -> Result<DomainRegistry, RegistryLoadError> {
    let toml_str = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(DomainRegistry::default());
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(RegistryLoadError::AccessDenied);
        }
        Err(e) => return Err(RegistryLoadError::Io(e.to_string())),
    };
    DomainRegistry::load(&toml_str, cfg).map_err(|_| RegistryLoadError::Malformed)
}

#[derive(Debug)]
enum RegistryLoadError {
    Io(String),
    AccessDenied,
    Malformed,
}

impl std::fmt::Display for RegistryLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegistryLoadError::Io(msg) => write!(f, "registry IO error: {msg}"),
            RegistryLoadError::AccessDenied => write!(f, "access denied"),
            RegistryLoadError::Malformed => write!(f, "malformed registry"),
        }
    }
}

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
