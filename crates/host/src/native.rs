#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.
//!
//! Reads length-prefixed JSON OtpRequest frames from stdin, runs the
//! engine pipeline (registry → sources → merge → match), and writes
//! a RetrievalOutcome frame to stdout.

use std::io::{self, Read, Write};

use otp_core::config::Config;
use otp_core::engine::{self, SourceReader};
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{OtpRequest, RetrievalOutcome};
use otp_readers::mail::MailReader;
use otp_readers::messages::MessagesReader;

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

    let readers: Vec<Box<dyn SourceReader>> = build_readers(cfg);
    let reader_refs: Vec<&dyn SourceReader> = readers.iter().map(|r| r.as_ref()).collect();

    let mut outcome = engine::retrieve(&registry, &capped_req, &reader_refs, cfg);

    if !outcome.ok {
        eprintln!(
            "native host: domain {}: {}",
            capped_req.domain, outcome.message
        );
    }

    // Retry when no message arrived yet or the sources are transiently
    // unavailable (chat.db lock, mail dir missing, etc.).  Expired and
    // ambiguous codes are final and return immediately.
    if is_retryable(&outcome) && capped_req.wait_seconds > 0 {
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

            attempts += 1;
            outcome = engine::retrieve(&registry, &capped_req, &reader_refs, cfg);

            if sources_down(&outcome) {
                eprintln!(
                    "native host: domain {}: retry attempt {attempts} hit source failure: {}",
                    capped_req.domain, outcome.message
                );
            }
            if !is_retryable(&outcome) {
                return outcome;
            }
            backoff = backoff.saturating_mul(2);
        }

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

/// True when the outcome says the sources themselves were unavailable.
///
/// The `MailUnavailable`/`AccessDenied` arms are defensive: the native path
/// always passes two readers, whose all-fail collapses to
/// `messages_db_unavailable`; a future single-reader path would surface
/// these directly.
fn sources_down(outcome: &RetrievalOutcome) -> bool {
    outcome.message == OtpError::MessagesDbUnavailable.message()
        || outcome.message == OtpError::MailUnavailable.message()
        || outcome.message == OtpError::AccessDenied.message()
}

/// True when the outcome justifies retrying — no match yet, or sources
/// were temporarily unavailable (the OTP may simply not have arrived).
fn is_retryable(outcome: &RetrievalOutcome) -> bool {
    outcome.message == OtpError::NoMatchingOtp.message() || sources_down(outcome)
}

fn build_readers(cfg: &Config) -> Vec<Box<dyn SourceReader>> {
    let db_path = expand_path(&cfg.default_db_path);
    let mail_path = expand_path(&cfg.default_mail_path);
    vec![
        Box::new(MessagesReader::new(db_path, cfg.clone())) as Box<dyn SourceReader>,
        Box::new(MailReader::new(mail_path)) as Box<dyn SourceReader>,
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(message: &str) -> RetrievalOutcome {
        RetrievalOutcome {
            ok: false,
            code: None,
            source: None,
            message: message.to_string(),
        }
    }

    #[test]
    fn no_match_and_source_failures_are_retryable() {
        assert!(is_retryable(&outcome(OtpError::NoMatchingOtp.message())));
        assert!(sources_down(&outcome(
            OtpError::MessagesDbUnavailable.message()
        )));
        assert!(sources_down(&outcome(OtpError::MailUnavailable.message())));
        assert!(sources_down(&outcome(OtpError::AccessDenied.message())));
    }

    #[test]
    fn final_outcomes_are_not_retryable() {
        for msg in [
            OtpError::AmbiguousOtp.message(),
            OtpError::OtpExpired.message(),
            OtpError::DomainNotConfigured.message(),
            OtpError::Timeout.message(),
            OtpError::InvalidRequest.message(),
        ] {
            assert!(!is_retryable(&outcome(msg)), "{msg} must not retry");
        }
    }
}
