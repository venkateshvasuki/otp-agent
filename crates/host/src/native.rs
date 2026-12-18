#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.
//!
//! Reads length-prefixed JSON OtpRequest frames from stdin, runs the
//! engine pipeline (registry → sources → merge → match), and writes
//! a RetrievalOutcome frame to stdout.

use std::io::{self, Read, Write};
use std::path::Path;

use otp_core::config::{read_trusted_file, Config, TrustedFileError};
use otp_core::engine::{self, SourceReader};
use otp_core::error::OtpError;
use otp_core::registry::DomainRegistry;
use otp_core::types::{Action, OtpRequest, RetrievalOutcome};
use otp_readers::gmail::GmailReader;
use otp_readers::mail::MailReader;
use otp_readers::messages::MessagesReader;

use crate::protocol;

#[derive(serde::Serialize)]
struct ExtensionConfig {
    non_otp_types: Vec<String>,
    native_timeout_ms: u64,
    wait_seconds: u64,
}

#[derive(serde::Serialize)]
struct NativeResponse {
    #[serde(flatten)]
    outcome: RetrievalOutcome,
    config: ExtensionConfig,
}

fn extension_config(cfg: &Config) -> ExtensionConfig {
    ExtensionConfig {
        non_otp_types: cfg.non_otp_types.clone(),
        native_timeout_ms: cfg.native_timeout_ms,
        wait_seconds: cfg.extension_wait_seconds.min(cfg.native_timeout_ms / 1000),
    }
}

fn native_response(outcome: RetrievalOutcome, cfg: &Config) -> NativeResponse {
    NativeResponse {
        outcome,
        config: extension_config(cfg),
    }
}

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop(cfg: &Config) {
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock(), cfg);
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(reader: &mut R, writer: &mut W, cfg: &Config) {
    let frame = match protocol::read_frame(reader, cfg.max_frame_size) {
        Ok(Some(payload)) => payload,
        Ok(None) => return,
        Err(_) => {
            eprintln!("native host: protocol read error, sending invalid_request");
            let resp = native_response(RetrievalOutcome::failure(OtpError::InvalidRequest), cfg);
            if let Ok(json) = serde_json::to_string(&resp) {
                let _ = protocol::write_frame(writer, &json, cfg.max_frame_size);
            }
            return;
        }
    };

    let outcome = handle_request(&frame, cfg);
    let resp = native_response(outcome, cfg);
    let json = serde_json::to_string(&resp).unwrap_or_else(|_| {
        serde_json::to_string(&native_response(
            RetrievalOutcome::failure(OtpError::InvalidRequest),
            cfg,
        ))
        .unwrap_or_default()
    });

    if protocol::write_frame(writer, &json, cfg.max_frame_size).is_err() {
        return;
    }
    serve(reader, writer, cfg);
}

/// Parse a JSON frame, dispatch the action, and return the outcome.
fn handle_request(payload: &str, cfg: &Config) -> RetrievalOutcome {
    let req: OtpRequest = match serde_json::from_str(payload) {
        Ok(r) => r,
        // The serde error names the bad variant/type only; request frames
        // carry no message bodies, so it is safe to log.
        Err(e) => {
            eprintln!("native host: invalid request: {e}");
            return RetrievalOutcome::failure(OtpError::InvalidRequest);
        }
    };

    match req.action {
        Action::GetOtp => {
            let outcome = execute_get_otp(&req, cfg);
            crate::status::record_retrieval(
                &cfg.resolve_path(&cfg.default_status_path),
                &req.domain,
                &outcome,
            );
            outcome
        }
    }
}

/// Load the registry, query both sources, merge, and run the engine.
///
/// When the first attempt yields `no_matching_otp`, the host retries with
/// doubling backoff from `retry_initial_backoff_secs` up to the server-capped
/// wait window.
/// `otp_expired` and `ambiguous_otp` are final and are returned immediately.
fn execute_get_otp(req: &OtpRequest, cfg: &Config) -> RetrievalOutcome {
    if !crate::cli::valid_domain(&req.domain) {
        return RetrievalOutcome::failure(OtpError::InvalidDomain);
    }
    // Design §5: server-side caps regardless of what the extension requests;
    // an omitted window falls back to the configured default.
    let resolved_age = req.resolved_max_age(cfg.default_max_age_seconds);
    let capped_req = OtpRequest {
        max_age_seconds: Some(resolved_age.min(cfg.server_max_age_seconds)),
        wait_seconds: req.wait_seconds.min(cfg.server_max_wait_seconds),
        ..req.clone()
    };

    let registry_path = cfg.resolve_path(&cfg.default_registry_path);
    let registry = match load_registry(&registry_path, cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "native host: registry load failed at {}: {}",
                registry_path.display(),
                e.message()
            );
            return RetrievalOutcome::failure(e);
        }
    };

    let readers: Vec<Box<dyn SourceReader>> = build_readers(cfg);
    let reader_refs: Vec<&dyn SourceReader> = readers.iter().map(|r| r.as_ref()).collect();

    let outcome = engine::retrieve(&registry, &capped_req, &reader_refs, cfg);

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
        // A zero backoff would busy-loop until the window expires.
        let backoff = std::time::Duration::from_secs(cfg.retry_initial_backoff_secs.max(1));
        return retry_until(
            deadline,
            backoff,
            0,
            &registry,
            &capped_req,
            &reader_refs,
            cfg,
        );
    }

    outcome
}

#[allow(clippy::too_many_arguments)]
fn retry_until(
    deadline: std::time::Instant,
    backoff: std::time::Duration,
    attempts: u32,
    registry: &DomainRegistry,
    req: &OtpRequest,
    reader_refs: &[&dyn SourceReader],
    cfg: &Config,
) -> RetrievalOutcome {
    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
    if remaining.is_zero() {
        eprintln!(
            "native host: domain {}: wait window elapsed after {attempts} retry attempt(s), returning timeout",
            req.domain
        );
        return RetrievalOutcome::failure(OtpError::Timeout);
    }
    std::thread::sleep(backoff.min(remaining));

    let attempts = attempts + 1;
    let outcome = engine::retrieve(registry, req, reader_refs, cfg);

    if sources_down(&outcome) {
        eprintln!(
            "native host: domain {}: retry attempt {attempts} hit source failure: {}",
            req.domain, outcome.message
        );
    }
    if !is_retryable(&outcome) {
        return outcome;
    }
    retry_until(
        deadline,
        backoff.saturating_mul(2),
        attempts,
        registry,
        req,
        reader_refs,
        cfg,
    )
}

/// True when the outcome says the sources themselves were unavailable.
///
/// The `MailUnavailable`/`AccessDenied` arms are defensive: the native path
/// always passes multiple readers, whose all-fail collapses to
/// `messages_db_unavailable`; a future single-reader path would surface
/// these directly.
fn sources_down(outcome: &RetrievalOutcome) -> bool {
    matches!(
        outcome.error,
        Some(OtpError::MessagesDbUnavailable)
            | Some(OtpError::MailUnavailable)
            | Some(OtpError::AccessDenied)
    )
}

/// True when the outcome justifies retrying — no match yet, or sources
/// were temporarily unavailable (the OTP may simply not have arrived).
fn is_retryable(outcome: &RetrievalOutcome) -> bool {
    matches!(outcome.error, Some(OtpError::NoMatchingOtp)) || sources_down(outcome)
}

fn build_readers(cfg: &Config) -> Vec<Box<dyn SourceReader>> {
    let db_path = cfg.resolve_path(&cfg.default_db_path);
    let mail_path = cfg.resolve_path(&cfg.default_mail_path);
    let token_path = cfg.resolve_path(&cfg.default_gmail_token_path);
    vec![
        Box::new(MessagesReader::new(
            db_path.to_string_lossy().into_owned(),
            cfg.clone(),
        )) as Box<dyn SourceReader>,
        Box::new(MailReader::new(
            mail_path.to_string_lossy().into_owned(),
            cfg.mail_max_message_bytes,
        )) as Box<dyn SourceReader>,
        Box::new(GmailReader::new(
            token_path.to_string_lossy().into_owned(),
            cfg.clone(),
        )) as Box<dyn SourceReader>,
    ]
}

/// Read and parse the registry file.
fn load_registry(path: &Path, cfg: &Config) -> Result<DomainRegistry, OtpError> {
    let toml_str = read_trusted_file(path, cfg.registry_max_bytes).map_err(|e| match e {
        TrustedFileError::PermissionDenied | TrustedFileError::Unsafe => OtpError::AccessDenied,
        TrustedFileError::NotFound | TrustedFileError::TooLarge | TrustedFileError::Io(_) => {
            OtpError::InvalidRequest
        }
    })?;
    DomainRegistry::load(&toml_str, cfg).map_err(|_| OtpError::InvalidRequest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_match_and_source_failures_are_retryable() {
        assert!(is_retryable(&RetrievalOutcome::failure(
            OtpError::NoMatchingOtp
        )));
        assert!(sources_down(&RetrievalOutcome::failure(
            OtpError::MessagesDbUnavailable
        )));
        assert!(sources_down(&RetrievalOutcome::failure(
            OtpError::MailUnavailable
        )));
        assert!(sources_down(&RetrievalOutcome::failure(
            OtpError::AccessDenied
        )));
    }

    #[test]
    fn final_outcomes_are_not_retryable() {
        for err in [
            OtpError::AmbiguousOtp,
            OtpError::OtpExpired,
            OtpError::DomainNotConfigured,
            OtpError::Timeout,
            OtpError::InvalidRequest,
        ] {
            assert!(
                !is_retryable(&RetrievalOutcome::failure(err)),
                "{err:?} must not retry"
            );
        }
    }
}
