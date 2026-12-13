#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.
//!
//! Reads length-prefixed JSON OtpRequest frames from stdin, runs the
//! engine pipeline (registry → sources → merge → match), and writes
//! a RetrievalOutcome frame to stdout.

use std::io::{self, Read, Write};

use otp_core::config::Config;
use otp_core::engine;
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RawMessage, RetrievalOutcome};
use otp_readers::{mail, messages};

use crate::protocol;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}; using built-in defaults");
            Config::default()
        }
    };
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock(), &cfg);
}

/// Build a fail-closed RetrievalOutcome from an OtpError.
fn failure(err: OtpError) -> RetrievalOutcome {
    RetrievalOutcome {
        ok: false,
        code: None,
        source: None,
        message: err.message().to_string(),
    }
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(reader: &mut R, writer: &mut W, cfg: &Config) {
    loop {
        let frame = match protocol::read_frame(reader, cfg.max_frame_size) {
            Ok(Some(payload)) => payload,
            Ok(None) => break,
            Err(_) => {
                eprintln!("native host: protocol read error, sending invalid_request");
                let resp = failure(OtpError::InvalidRequest);
                if let Ok(json) = serde_json::to_string(&resp) {
                    let _ = protocol::write_frame(writer, &json, cfg.max_frame_size);
                }
                break;
            }
        };

        let resp = handle_request(&frame, cfg);
        let json = serde_json::to_string(&resp).unwrap_or_else(|_| {
            serde_json::to_string(&failure(OtpError::InvalidRequest)).unwrap_or_default()
        });

        if protocol::write_frame(writer, &json, cfg.max_frame_size).is_err() {
            break;
        }
    }
}

/// Parse a JSON frame, dispatch the action, and return the outcome.
fn handle_request(payload: &str, cfg: &Config) -> RetrievalOutcome {
    let req: OtpRequest = match serde_json::from_str(payload) {
        Ok(r) => r,
        Err(_) => {
            eprintln!("native host: malformed JSON request");
            return failure(OtpError::InvalidRequest);
        }
    };

    match req.action.as_str() {
        "get_otp" => execute_get_otp(&req, cfg),
        _ => {
            eprintln!("native host: unknown action '{}'", req.action);
            failure(OtpError::InvalidRequest)
        }
    }
}

/// Load the registry, query both sources, merge, and run the engine.
///
/// When the first attempt yields `no_matching_otp`, the host retries with
/// increasing backoff (1s, 2s, 4s, …) up to the server-capped wait window.
/// `otp_expired` and `ambiguous_otp` are final and are returned immediately.
fn execute_get_otp(req: &OtpRequest, cfg: &Config) -> RetrievalOutcome {
    // Design §5: server-side caps regardless of what the extension requests.
    let mut capped_req = req.clone();
    if capped_req.max_age_seconds > cfg.server_max_age_seconds {
        capped_req.max_age_seconds = cfg.server_max_age_seconds;
    }
    if capped_req.wait_seconds > cfg.server_max_wait_seconds {
        capped_req.wait_seconds = cfg.server_max_wait_seconds;
    }

    let registry_path = expand_path(&cfg.default_registry_path);
    let registry = match load_registry(&registry_path, cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "native host: registry load failed at {registry_path}: {}",
                e.message()
            );
            return failure(e);
        }
    };

    let merged = match collect_all_sources(&capped_req, cfg) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("native host: source collection failed: {}", e.message());
            return failure(e);
        }
    };

    let mut outcome = engine::retrieve(&registry, &capped_req, &merged, cfg);

    // Only retry when there are no matching messages at all — the code may
    // not have arrived yet.  Expired and ambiguous are final.
    if outcome.message == OtpError::NoMatchingOtp.message() && capped_req.wait_seconds > 0 {
        // An absurd window would overflow Instant addition; skip retry instead.
        let Some(deadline) = std::time::Instant::now()
            .checked_add(std::time::Duration::from_secs(capped_req.wait_seconds))
        else {
            return outcome;
        };
        let mut backoff = std::time::Duration::from_secs(1);
        let mut attempts: u32 = 0;

        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            let sleep = backoff.min(remaining);
            std::thread::sleep(sleep);

            let merged = match collect_all_sources(&capped_req, cfg) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!(
                        "native host: domain {}: retry source collection failed: {}",
                        capped_req.domain,
                        e.message()
                    );
                    backoff = backoff.saturating_mul(2);
                    continue;
                }
            };
            attempts += 1;
            outcome = engine::retrieve(&registry, &capped_req, &merged, cfg);

            // Stop on anything other than "still no match".
            if outcome.message != OtpError::NoMatchingOtp.message() {
                return outcome;
            }
            backoff = backoff.saturating_mul(2);
        }

        // Window elapsed without a unique match.
        eprintln!(
            "native host: domain {}: wait window elapsed after {attempts} retry attempt(s), returning timeout",
            capped_req.domain
        );
        return RetrievalOutcome {
            ok: false,
            code: None,
            source: None,
            message: OtpError::Timeout.message().to_string(),
        };
    }

    outcome
}

/// Query both sources concurrently; degrade on one failure.
fn collect_all_sources(req: &OtpRequest, cfg: &Config) -> Result<Vec<RawMessage>, OtpError> {
    let db_path = expand_path(&cfg.default_db_path);
    let mail_path = expand_path(&cfg.default_mail_path);

    std::thread::scope(|s| {
        let h_msgs = s.spawn(|| messages::query_messages(&db_path, req.max_age_seconds, cfg));
        let h_mail = s.spawn(|| mail::query_mail(&mail_path, req.max_age_seconds));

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

/// Read and parse the registry file.
fn load_registry(path: &str, cfg: &Config) -> Result<DomainRegistry, OtpError> {
    let toml_str = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => OtpError::AccessDenied,
        _ => OtpError::InvalidRequest,
    })?;
    DomainRegistry::load(&toml_str, cfg).map_err(|_| OtpError::InvalidRequest)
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
