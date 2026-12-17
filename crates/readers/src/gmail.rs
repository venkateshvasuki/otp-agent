#![forbid(unsafe_code)]

//! Gmail reader — reads OTP messages via Gmail API with read-only OAuth.
//!
//! Reads a bearer token from a file, queries the Gmail API for recent
//! messages, and returns [`RawMessage`] items with [`Source::Gmail`].
//! The requested scope is `https://www.googleapis.com/auth/gmail.readonly`.
//! No token is ever written by the agent.

use otp_core::config::{read_trusted_file, Config};
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source, TimeWindow};
use std::path::Path;

use crate::mail_identity;
use crate::mime;
use crate::normalize;

const GMAIL_API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

// ── Transport trait ────────────────────────────────────────────────

/// Pluggable HTTP transport for the Gmail API, swappable in tests.
pub trait GmailTransport: Send + Sync {
    /// HTTP GET with a bearer token, returning the response body as UTF-8.
    fn get(&self, url: &str, bearer_token: &str) -> Result<String, OtpError>;
}

// ── Real transport ─────────────────────────────────────────────────

struct RealTransport {
    agent: ureq::Agent,
    /// `format=raw` includes inline base64 attachments; an oversized mail
    /// must not balloon inside the decoder.
    max_body_bytes: u64,
}

impl RealTransport {
    fn new(cfg: &Config) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(cfg.gmail_timeout_secs)))
                .build()
                .into(),
            max_body_bytes: cfg.gmail_max_body_bytes,
        }
    }
}

impl GmailTransport for RealTransport {
    fn get(&self, url: &str, bearer_token: &str) -> Result<String, OtpError> {
        let resp = self
            .agent
            .get(url)
            .header("Authorization", &format!("Bearer {bearer_token}"))
            .call();

        match resp {
            Ok(r) => {
                // An oversized body fails the read and skips the message
                // instead of ballooning memory.
                r.into_body()
                    .with_config()
                    .limit(self.max_body_bytes)
                    .read_to_string()
                    .map_err(|_| OtpError::AccessDenied)
            }
            Err(e) => Err(map_transport_error(&e)),
        }
    }
}

/// Maps a transport failure to the error catalog. Pure, so the production
/// transport's policy is unit-testable without a network.
///
/// 401/403 are the known auth failures; the catalog has no service-status
/// variant, so every other failure degrades to AccessDenied as well.
fn map_transport_error(err: &ureq::Error) -> OtpError {
    match err {
        ureq::Error::Timeout(_) => OtpError::Timeout,
        ureq::Error::StatusCode(401) | ureq::Error::StatusCode(403) => OtpError::AccessDenied,
        _ => OtpError::AccessDenied,
    }
}

// ── GmailReader ────────────────────────────────────────────────────

/// A reader that queries the Gmail API for OTP messages.
pub struct GmailReader {
    token_path: String,
    cfg: Config,
    transport: Box<dyn GmailTransport>,
}

impl GmailReader {
    /// Creates a reader that uses the OAuth bearer token at `token_path`.
    pub fn new(token_path: String, cfg: Config) -> Self {
        let transport = Box::new(RealTransport::new(&cfg));
        Self {
            token_path,
            cfg,
            transport,
        }
    }

    /// Creates a reader with a custom transport (for testing).
    pub fn with_transport(
        token_path: String,
        cfg: Config,
        transport: Box<dyn GmailTransport>,
    ) -> Self {
        Self {
            token_path,
            cfg,
            transport,
        }
    }
}

impl SourceReader for GmailReader {
    fn read(&self, window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
        query_gmail(
            &self.token_path,
            window.max_age_seconds,
            &self.cfg,
            self.transport.as_ref(),
        )
    }
}

// ── Query pipeline ─────────────────────────────────────────────────

fn read_token(path: &str, max_bytes: u64) -> Result<String, OtpError> {
    let token =
        read_trusted_file(Path::new(path), max_bytes).map_err(|_| OtpError::AccessDenied)?;
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(OtpError::AccessDenied);
    }
    Ok(token)
}

fn query_gmail(
    token_path: &str,
    max_age_seconds: u64,
    cfg: &Config,
    transport: &dyn GmailTransport,
) -> Result<Vec<RawMessage>, OtpError> {
    let token = read_token(token_path, cfg.gmail_token_max_bytes)?;

    let cutoff = chrono::Utc::now().timestamp() - max_age_seconds as i64;

    let list_url = format!(
        "{GMAIL_API_BASE}/messages?q=after:{cutoff}&maxResults={}",
        cfg.messages_limit
    );
    let list_json = transport.get(&list_url, &token)?;
    let ids = parse_message_ids(&list_json)?;

    let id_count = ids.len();
    let (messages, _) = ids.into_iter().fold(
        (Vec::new(), std::collections::HashSet::new()),
        |(messages, seen_ids): (Vec<RawMessage>, std::collections::HashSet<String>), id| {
            if seen_ids.contains(&id) {
                return (messages, seen_ids);
            }
            let seen_ids = seen_ids
                .into_iter()
                .chain(std::iter::once(id.clone()))
                .collect();
            match fetch_one(transport, &token, &id) {
                Some(msg) => (
                    messages.into_iter().chain(std::iter::once(msg)).collect(),
                    seen_ids,
                ),
                None => (messages, seen_ids),
            }
        },
    );

    if id_count > 0 && messages.is_empty() {
        return Err(OtpError::AccessDenied);
    }

    Ok(messages)
}

fn fetch_one(transport: &dyn GmailTransport, token: &str, id: &str) -> Option<RawMessage> {
    let get_url = format!("{GMAIL_API_BASE}/messages/{id}?format=raw");
    let get_json = transport.get(&get_url, token).ok()?;
    let raw_rfc2822 = parse_raw_field(&get_json)?;
    let sender = normalize::sender_id(&extract_from_header(&raw_rfc2822)?);
    let body = mime::decode_body(&raw_rfc2822)?;
    let received_at = parse_date_header(&raw_rfc2822, 0);

    Some(RawMessage {
        source: Source::Gmail,
        sender,
        received_at,
        body,
    })
}

// ── JSON helpers ───────────────────────────────────────────────────

fn parse_message_ids(json: &str) -> Result<Vec<String>, OtpError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| OtpError::AccessDenied)?;
    let arr = v["messages"].as_array();
    let ids: Vec<String> = arr
        .into_iter()
        .flat_map(|a| a.iter())
        .filter_map(|m| m["id"].as_str().map(String::from))
        .collect();
    Ok(ids)
}

fn parse_raw_field(json: &str) -> Option<Vec<u8>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let raw = v["raw"].as_str()?;
    Some(decode_base64url(raw))
}

// ── Base64url decoder ──────────────────────────────────────────────

fn decode_base64url(input: &str) -> Vec<u8> {
    let remapped = input.replace('-', "+").replace('_', "/");
    mime::decode_base64(remapped.as_bytes())
}

// ── RFC 2822 helpers ───────────────────────────────────────────────

/// Extracts the address from the `From:` header of raw RFC 2822 content.
fn extract_from_header(raw: &[u8]) -> Option<String> {
    enum Scan {
        Seeking,
        InFrom(String),
        Done(String),
    }

    let text = String::from_utf8_lossy(raw);
    let state = text.lines().fold(Scan::Seeking, |state, line| match state {
        Scan::Done(value) => Scan::Done(value),
        Scan::Seeking => {
            if line.to_lowercase().starts_with("from:") {
                Scan::InFrom(line[5..].trim().to_string())
            } else if line.is_empty() {
                Scan::Done(String::new())
            } else {
                Scan::Seeking
            }
        }
        Scan::InFrom(value) => {
            if line.starts_with(' ') || line.starts_with('\t') {
                Scan::InFrom(format!("{value} {}", line.trim()))
            } else {
                Scan::Done(value)
            }
        }
    });

    match state {
        Scan::InFrom(value) | Scan::Done(value) if !value.is_empty() => {
            Some(mail_identity::extract_sender_address(&value))
        }
        _ => None,
    }
}

/// Extracts the Unix timestamp from the `Date:` header, falling back to 0 (fail-closed).
fn parse_date_header(raw: &[u8], fallback: i64) -> i64 {
    let text = String::from_utf8_lossy(raw);
    text.lines()
        .take_while(|line| !line.is_empty())
        .find_map(|line| {
            line.to_lowercase()
                .starts_with("date:")
                .then(|| parse_rfc2822_date(line[5..].trim()).unwrap_or(fallback))
        })
        .unwrap_or(fallback)
}

fn parse_rfc2822_date(raw: &str) -> Option<i64> {
    let cleaned = raw
        .trim_end_matches(')')
        .rsplit_once('(')
        .map_or(raw, |(head, _)| head);
    let cleaned = cleaned.trim();
    chrono::DateTime::parse_from_rfc2822(cleaned)
        .ok()
        .map(|dt| dt.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_errors_map_to_catalog() {
        assert_eq!(
            map_transport_error(&ureq::Error::StatusCode(401)).message(),
            "access_denied"
        );
        assert_eq!(
            map_transport_error(&ureq::Error::StatusCode(403)).message(),
            "access_denied"
        );
        // No service-status variant exists; rate limits and 5xx degrade too.
        assert_eq!(
            map_transport_error(&ureq::Error::StatusCode(429)).message(),
            "access_denied"
        );
        assert_eq!(
            map_transport_error(&ureq::Error::StatusCode(500)).message(),
            "access_denied"
        );
    }
}
