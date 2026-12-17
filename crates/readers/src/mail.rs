#![forbid(unsafe_code)]

//! Apple Mail reader — scans .emlx files read-only.
//!
//! Each `.emlx` file consists of a leading byte-count line, followed by the
//! raw RFC 5322 email content, and an optional XML plist trailer.  This
//! module parses the minimal headers needed (`From`, `Date`, `Subject`,
//! `Message-ID`), filters by time window, deduplicates by `Message-ID`, and
//! returns [`RawMessage`] items for the OTP extraction pipeline.

use chrono::{DateTime, Utc};
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source, TimeWindow};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::mime;
use crate::normalize;

/// Bytes read first to locate the Date header before reading a full message.
const HEADER_PREFIX_BYTES: u64 = 64 * 1024;

/// A reader that scans an Apple Mail store directory.
pub struct MailReader {
    store_root: String,
    max_message_bytes: u64,
}

impl MailReader {
    /// Creates a reader that scans `.emlx` files under the given store root,
    /// skipping any message larger than `max_message_bytes`.
    pub fn new(store_root: String, max_message_bytes: u64) -> Self {
        Self {
            store_root,
            max_message_bytes,
        }
    }
}

impl SourceReader for MailReader {
    fn read(&self, window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
        query_mail(
            &self.store_root,
            window.max_age_seconds,
            self.max_message_bytes,
        )
    }
}

/// Scans a Mail store directory for `.emlx` files and returns raw messages
/// received within `max_age_seconds` of now.
///
/// The store root is typically `~/Library/Mail`.  The `V<n>` version
/// directories are discovered automatically.
pub fn query_mail(
    store_root: &str,
    max_age_seconds: u64,
    max_message_bytes: u64,
) -> Result<Vec<RawMessage>, OtpError> {
    let root = Path::new(store_root);
    if !root.is_dir() {
        return Err(OtpError::MailUnavailable);
    }

    let cutoff = Utc::now().timestamp() - max_age_seconds as i64;

    let emlx_files = discover_emlx_files(root);
    if emlx_files.is_empty() {
        return Ok(Vec::new());
    }

    let (messages, _) = emlx_files.into_iter().fold(
        (Vec::new(), HashSet::new()),
        |(messages, seen_ids), path| {
            collect_emlx_file(&path, max_message_bytes, cutoff, messages, seen_ids)
        },
    );

    Ok(messages)
}

fn collect_emlx_file(
    path: &Path,
    max_message_bytes: u64,
    cutoff: i64,
    messages: Vec<RawMessage>,
    seen_ids: HashSet<String>,
) -> (Vec<RawMessage>, HashSet<String>) {
    // Cap: skip files larger than max_message_bytes without reading them.
    let skip = |messages: Vec<RawMessage>, seen_ids: HashSet<String>| (messages, seen_ids);
    if file_size(path) > Some(max_message_bytes) {
        return skip(messages, seen_ids);
    }

    // Read only a header-sized prefix first; old messages are dropped
    // before their full body is loaded.
    let Some(prefix) = read_prefix(path, HEADER_PREFIX_BYTES) else {
        return skip(messages, seen_ids);
    };
    let received_at = date_from_emlx_header(&prefix)
        .map(|d| d.timestamp())
        .unwrap_or_else(|| file_mtime(path).unwrap_or(0));
    if received_at < cutoff {
        return skip(messages, seen_ids);
    }

    let Ok(content) = fs::read(path) else {
        return skip(messages, seen_ids);
    };
    let Ok(msg) = parse_emlx(&content, path) else {
        return skip(messages, seen_ids);
    };
    let dedup_key = msg
        .message_id
        .clone()
        .unwrap_or_else(|| format!("{}:{}", path.display(), received_at));
    if seen_ids.contains(&dedup_key) {
        return skip(messages, seen_ids);
    }
    let seen_ids = seen_ids
        .into_iter()
        .chain(std::iter::once(dedup_key))
        .collect();
    let Some(body) = mime::decode_body(&msg.raw) else {
        return (messages, seen_ids);
    };
    let sender = normalize::sender_id(&extract_addr(&msg.from));
    let messages = messages
        .into_iter()
        .chain(std::iter::once(RawMessage {
            source: Source::Mail,
            sender,
            received_at,
            body,
        }))
        .collect();
    (messages, seen_ids)
}

/// Parsed content from a single `.emlx` file.
#[allow(dead_code)]
struct EmlxMessage {
    from: String,
    date: Option<DateTime<Utc>>,
    subject: String,
    message_id: Option<String>,
    /// Raw RFC 5322 content (headers + body).
    raw: Vec<u8>,
}

/// Reads at most `limit` bytes from the start of a file.
fn read_prefix(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    std::io::BufReader::new(file)
        .take(limit)
        .bytes()
        .collect::<Result<Vec<u8>, _>>()
        .ok()
}

/// Extracts the `Date:` header from an .emlx header prefix.
fn date_from_emlx_header(data: &[u8]) -> Option<DateTime<Utc>> {
    let body_start = data.iter().position(|&b| b == b'\n')?;
    let count_line = &data[..body_start];
    let count_str = std::str::from_utf8(count_line.trim_ascii_end()).ok()?;
    count_str.parse::<usize>().ok()?;
    let email_bytes = &data[body_start + 1..];
    let header_end = find_header_end(email_bytes);
    let header_bytes = &email_bytes[..header_end];
    let unfolded = unfold_headers(header_bytes);
    unfolded
        .split(|&b| b == b'\n')
        .find_map(|line| header_value(line, b"date:").map(|val| parse_email_date(&val)))
        .flatten()
}

/// Parses a single `.emlx` file into an [`EmlxMessage`].
///
/// The `.emlx` layout is a decimal byte-count line, followed by that many
/// bytes of RFC 5322 content, optionally followed by an XML plist trailer.
/// Returns `Err` when the byte-count line is missing or invalid, or when the
/// declared count exceeds the remaining data.
fn parse_emlx(data: &[u8], _path: &Path) -> Result<EmlxMessage, &'static str> {
    let body_start = data.iter().position(|&b| b == b'\n').ok_or("no newline")?;

    let count_line = &data[..body_start];
    let count_str =
        std::str::from_utf8(count_line.trim_ascii_end()).map_err(|_| "count line not utf-8")?;
    let declared: usize = count_str.parse().map_err(|_| "byte count not an integer")?;

    let after_count = &data[body_start + 1..];

    if declared > after_count.len() {
        return Err("byte count exceeds remaining data");
    }

    // Email content is exactly `declared` bytes after the count line.
    // The optional XML plist trailer follows; we ignore it.
    let email_bytes = &after_count[..declared];

    let headers = parse_headers(email_bytes);

    Ok(EmlxMessage {
        from: headers.from,
        date: headers.date,
        subject: headers.subject,
        message_id: headers.message_id,
        raw: email_bytes.to_vec(),
    })
}

/// Minimal set of RFC 5322 headers needed for OTP extraction.
struct ParsedHeaders {
    from: String,
    date: Option<DateTime<Utc>>,
    subject: String,
    message_id: Option<String>,
}

/// Extracts the key headers from raw RFC 5322 bytes.
///
/// Handles folded header lines (continuation lines starting with space or
/// tab) by unwrapping them before extraction.
fn parse_headers(raw: &[u8]) -> ParsedHeaders {
    let header_end = find_header_end(raw);
    let header_bytes = &raw[..header_end];

    let unfolded = unfold_headers(header_bytes);

    unfolded
        .split(|&b| b == b'\n')
        .filter(|line| !line.is_empty())
        .fold(
            ParsedHeaders {
                from: String::new(),
                date: None,
                subject: String::new(),
                message_id: None,
            },
            |headers, line| {
                let has_from = header_value(line, b"from:").is_some();
                let from = if has_from && headers.from.is_empty() {
                    header_value(line, b"from:").unwrap_or(headers.from)
                } else {
                    headers.from
                };
                let date = if !has_from && headers.date.is_none() {
                    header_value(line, b"date:")
                        .and_then(|val| parse_email_date(&val))
                        .or(headers.date)
                } else {
                    headers.date
                };
                let subject = if headers.subject.is_empty() {
                    header_value(line, b"subject:").unwrap_or(headers.subject)
                } else {
                    headers.subject
                };
                let message_id = if headers.message_id.is_none() {
                    header_value(line, b"message-id:").or(headers.message_id)
                } else {
                    headers.message_id
                };
                ParsedHeaders {
                    from,
                    date,
                    subject,
                    message_id,
                }
            },
        )
}

/// Finds the end of RFC 5322 headers (the first blank line).
fn find_header_end(data: &[u8]) -> usize {
    data.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 2)
        .or_else(|| data.windows(2).position(|w| w == b"\n\n"))
        .unwrap_or(data.len())
}

/// Unfolds RFC 5322 folded headers: joins continuation lines (starting with
/// space or tab) onto the previous line, replacing the CRLF/newline with a
/// space.
fn unfold_headers(data: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(data);
    let folded = text.lines().take_while(|line| !line.is_empty()).fold(
        Vec::<String>::new(),
        |lines, line| {
            if line.starts_with(' ') || line.starts_with('\t') {
                // Continuation: append with a single space.
                match lines.split_last() {
                    Some((last, rest)) => rest
                        .iter()
                        .cloned()
                        .chain(std::iter::once(format!("{last} {}", line.trim_start())))
                        .collect(),
                    None => vec![format!(" {}", line.trim_start())],
                }
            } else {
                lines
                    .into_iter()
                    .chain(std::iter::once(line.to_string()))
                    .collect()
            }
        },
    );
    folded.join("\n").into_bytes()
}

/// Case-insensitive header name match, returning the trimmed value.
fn header_value(line: &[u8], name: &[u8]) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    if lower.starts_with(name) {
        let val_bytes = &line[name.len()..];
        let val = String::from_utf8_lossy(val_bytes).trim().to_string();
        if val.is_empty() {
            return None;
        }
        return Some(val);
    }
    None
}

/// Parses an RFC 5322 `Date:` header value into a UTC [`DateTime`].
fn parse_email_date(raw: &str) -> Option<DateTime<Utc>> {
    // Strip trailing comments like " (EST)".
    let cleaned = raw
        .trim_end_matches(')')
        .rsplit_once('(')
        .map_or(raw, |(head, _)| head);
    let cleaned = cleaned.trim();

    // Try RFC 2822 format first (most common).
    if let Ok(dt) = DateTime::parse_from_rfc2822(cleaned) {
        return Some(dt.with_timezone(&Utc));
    }

    // Fallback: try a few known formats.
    // Formats with %z need DateTime::parse_from_str (FixedOffset).
    if let Ok(dt) = DateTime::parse_from_str(cleaned, "%d %b %Y %H:%M:%S %z") {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_str(cleaned, "%a, %d %b %Y %H:%M:%S %z") {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(cleaned, "%d %b %Y %H:%M:%S") {
        return Some(DateTime::from_naive_utc_and_offset(dt, Utc));
    }

    None
}

/// Extracts the email address from a `From:` header value.
///
/// Returns the addr-spec inside `<>` when present, otherwise the trimmed
/// value.
fn extract_addr(from: &str) -> String {
    if let Some(start) = from.find('<') {
        if let Some(end) = from[start..].find('>') {
            return from[start + 1..start + end].trim().to_string();
        }
    }
    from.trim().to_string()
}

/// Returns the size of a file in bytes.
fn file_size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|m| m.len())
}

/// Returns the modification time of a file as a Unix timestamp.
fn file_mtime(path: &Path) -> Option<i64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// Recursively discovers all `.emlx` files under the store root.
///
/// Uses `DirEntry::file_type()` which does not follow symlinks, so symlinks
/// pointing outside the store are skipped rather than followed.
fn discover_emlx_files(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|entry| {
            let Ok(ft) = entry.file_type() else {
                return Vec::new();
            };
            if ft.is_dir() {
                discover_emlx_files(&entry.path())
            } else if ft.is_file() && entry.path().extension().is_some_and(|e| e == "emlx") {
                vec![entry.path()]
            } else {
                // Non-regular entries (symlinks, sockets, etc.) are skipped.
                Vec::new()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── find_header_end ──────────────────────────────────────────────

    #[test]
    fn find_header_end_crlf() {
        let data = b"From: a\r\nTo: b\r\n\r\nbody";
        assert_eq!(find_header_end(data), 16); // points to \r of the blank line
    }

    #[test]
    fn find_header_end_lf_only() {
        let data = b"From: a\nTo: b\n\nbody";
        assert_eq!(find_header_end(data), 13); // points to \n of last header
    }

    #[test]
    fn find_header_end_no_body() {
        let data = b"From: a\r\nTo: b\r\n";
        assert_eq!(find_header_end(data), data.len());
    }

    // ── extract_addr ─────────────────────────────────────────────────

    #[test]
    fn extract_addr_angle_brackets() {
        assert_eq!(
            extract_addr("John Doe <john@example.com>"),
            "john@example.com"
        );
    }

    #[test]
    fn extract_addr_plain() {
        assert_eq!(extract_addr("john@example.com"), "john@example.com");
    }

    #[test]
    fn extract_addr_empty() {
        assert_eq!(extract_addr(""), "");
    }

    // ── parse_email_date ─────────────────────────────────────────────

    #[test]
    fn parse_email_date_rfc2822() {
        let dt = parse_email_date("Thu, 03 Dec 2026 12:00:00 +0000").expect("valid rfc2822 date");
        assert_eq!(dt.timestamp(), 1796299200);
    }

    #[test]
    fn parse_email_date_with_comment() {
        let dt =
            parse_email_date("Thu, 03 Dec 2026 12:00:00 +0000 (UTC)").expect("date with comment");
        assert_eq!(dt.timestamp(), 1796299200);
    }

    #[test]
    fn parse_email_date_invalid_is_none() {
        assert!(parse_email_date("not a date").is_none());
    }
}
