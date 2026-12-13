#![forbid(unsafe_code)]

//! Gmail reader — reads OTP messages via Gmail API with read-only OAuth.
//!
//! Reads a bearer token from a file, queries the Gmail API for recent
//! messages, and returns [`RawMessage`] items with [`Source::Gmail`].
//! The requested scope is `https://www.googleapis.com/auth/gmail.readonly`.
//! No token is ever written by the agent.

use std::fs;
use std::io::Read;
use std::sync::OnceLock;

use otp_core::config::Config;
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source, TimeWindow};

use crate::mail_identity;
use crate::mime;
use crate::normalize;

/// Default path for the Gmail OAuth bearer token file.
pub const DEFAULT_TOKEN_PATH: &str = "~/.config/otp-agent/gmail.token";

/// Gmail API read-only scope — token provisioning is a human step.
pub const GMAIL_READONLY_SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";

const GMAIL_API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

/// Lazily-initialised `ureq` agent with a 10-second timeout.
fn gmail_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(10)))
            .build()
            .into()
    })
}

// ── Transport trait ────────────────────────────────────────────────

/// Pluggable HTTP transport for the Gmail API, swappable in tests.
pub trait GmailTransport: Send + Sync {
    /// HTTP GET with a bearer token, returning the response body as UTF-8.
    fn get(&self, url: &str, bearer_token: &str) -> Result<String, OtpError>;
}

// ── Real transport ─────────────────────────────────────────────────

struct RealTransport;

impl GmailTransport for RealTransport {
    fn get(&self, url: &str, bearer_token: &str) -> Result<String, OtpError> {
        let resp = gmail_agent()
            .get(url)
            .header("Authorization", &format!("Bearer {bearer_token}"))
            .call()
            .map_err(|_| OtpError::AccessDenied)?;

        match resp.status().as_u16() {
            401 | 403 => Err(OtpError::AccessDenied),
            _ => resp
                .into_body()
                .read_to_string()
                .map_err(|_| OtpError::AccessDenied),
        }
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
        Self {
            token_path,
            cfg,
            transport: Box::new(RealTransport),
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

fn read_token(path: &str) -> Result<String, OtpError> {
    let mut f = fs::File::open(path).map_err(|_| OtpError::AccessDenied)?;
    let mut token = String::new();
    f.read_to_string(&mut token)
        .map_err(|_| OtpError::AccessDenied)?;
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
    let token = read_token(token_path)?;

    let now = chrono::Utc::now().timestamp();
    let cutoff = now - max_age_seconds as i64;

    let list_url = format!(
        "{GMAIL_API_BASE}/messages?q=after:{cutoff}&maxResults={}",
        cfg.messages_limit
    );
    let list_json = transport.get(&list_url, &token)?;
    let ids = parse_message_ids(&list_json)?;

    let mut messages: Vec<RawMessage> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    for id in ids {
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let get_url = format!("{GMAIL_API_BASE}/messages/{id}?format=raw");
        let get_json = match transport.get(&get_url, &token) {
            Ok(j) => j,
            Err(_) => continue,
        };
        let raw_rfc2822 = match parse_raw_field(&get_json) {
            Some(r) => r,
            None => continue,
        };
        let sender = match extract_from_header(&raw_rfc2822) {
            Some(s) => normalize::sender_id(&s),
            None => continue,
        };
        let body = match mime::decode_body(&raw_rfc2822) {
            Some(b) => b,
            None => continue,
        };
        let received_at = parse_date_header(&raw_rfc2822, now);

        messages.push(RawMessage {
            source: Source::Gmail,
            sender,
            received_at,
            body,
        });
    }

    Ok(messages)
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
    let mut filtered = input.replace('-', "+").replace('_', "/");
    let rem = filtered.len() % 4;
    if rem != 0 {
        for _ in rem..4 {
            filtered.push('=');
        }
    }
    let mut out = Vec::with_capacity(filtered.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for b in filtered.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    out
}

// ── RFC 2822 helpers ───────────────────────────────────────────────

/// Extracts the address from the `From:` header of raw RFC 2822 content.
fn extract_from_header(raw: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let mut from_val = String::new();
    let mut in_from = false;

    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.starts_with("from:") {
            from_val = line[5..].trim().to_string();
            in_from = true;
        } else if in_from && (line.starts_with(' ') || line.starts_with('\t')) {
            from_val.push(' ');
            from_val.push_str(line.trim());
        } else if in_from {
            break;
        }
        if line.is_empty() && !in_from {
            break;
        }
    }

    if from_val.is_empty() {
        return None;
    }
    Some(mail_identity::extract_sender_address(&from_val))
}

/// Extracts the Unix timestamp from the `Date:` header, falling back to `now`.
fn parse_date_header(raw: &[u8], fallback: i64) -> i64 {
    let text = String::from_utf8_lossy(raw);
    for line in text.lines() {
        let lower = line.to_lowercase();
        if lower.starts_with("date:") {
            let val = line[5..].trim();
            if let Some(ts) = parse_rfc2822_date(val) {
                return ts;
            }
            break;
        }
        if line.is_empty() {
            break;
        }
    }
    fallback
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
