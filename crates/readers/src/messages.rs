#![forbid(unsafe_code)]

//! Messages reader — reads chat.db (SQLite, read-only).

use chrono::Utc;
use otp_core::config::Config;
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source, TimeWindow};
use rusqlite::OpenFlags;
use std::str::FromStr;

use crate::normalize;

/// A reader that queries the Apple Messages database.
pub struct MessagesReader {
    db_path: String,
    cfg: Config,
}

impl MessagesReader {
    /// Creates a reader that queries `chat.db` at the given path.
    pub fn new(db_path: String, cfg: Config) -> Self {
        Self { db_path, cfg }
    }
}

impl SourceReader for MessagesReader {
    fn read(&self, window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
        query_messages(&self.db_path, window.max_age_seconds, &self.cfg)
    }
}

/// Queries recent inbound iMessage/SMS messages from `chat.db`.
///
/// Opens the database with `SQLITE_OPEN_READ_ONLY`. Returns rows where
/// `is_from_me = 0`, `text` is not NULL, and the timestamp falls within
/// `max_age_seconds` of now. Rows with a NULL `text` are skipped and handled
/// by the attributed-body decoder.
pub fn query_messages(
    db_path: &str,
    max_age_seconds: u64,
    cfg: &Config,
) -> Result<Vec<RawMessage>, OtpError> {
    if !std::path::Path::new(db_path).exists() {
        return Err(OtpError::MessagesDbUnavailable);
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn =
        rusqlite::Connection::open_with_flags(db_path, flags).map_err(|e| map_open_error(&e))?;

    // macOS `message.date` is Apple-epoch (seconds since 2001-01-01).
    let cutoff_apple =
        (Utc::now().timestamp() - max_age_seconds as i64) - normalize::APPLE_EPOCH_SECONDS;

    let query = "
        SELECT m.text, m.service, m.date, h.uncanonicalized_id
        FROM message m
        LEFT JOIN handle h ON m.handle_id = h.ROWID
        WHERE m.is_from_me = 0
          AND m.text IS NOT NULL
          AND m.date >= :cutoff
        ORDER BY m.date DESC
        LIMIT :limit
    ";

    let mut stmt = conn
        .prepare(query)
        .map_err(|_| OtpError::MessagesDbUnavailable)?;
    let rows = stmt
        .query_map(
            rusqlite::named_params! { ":cutoff": cutoff_apple, ":limit": cfg.messages_limit },
            |row| {
                let text: String = row.get(0)?;
                let service: Option<String> = row.get(1)?;
                let date: i64 = row.get(2)?;
                let sender_raw: Option<String> = row.get(3)?;
                Ok((text, service, date, sender_raw))
            },
        )
        .map_err(|_| OtpError::MessagesDbUnavailable)?;

    let mut messages = Vec::new();

    for row in rows {
        let (text, service, date, sender_raw) = match row {
            Ok(r) => r,
            Err(_) => continue,
        };
        if let Some(msg) = row_to_message(text, service, date, sender_raw, cfg) {
            messages.push(msg);
        }
    }

    Ok(messages)
}

fn row_to_message(
    text: String,
    service: Option<String>,
    date: i64,
    sender_raw: Option<String>,
    cfg: &Config,
) -> Option<RawMessage> {
    let received_at = normalize::apple_epoch_to_utc(date, cfg.ns_threshold)?.timestamp();
    // chat.db's service value is raw data; anything that does not name a
    // known source defaults to iMessage.
    let source = service
        .as_deref()
        .and_then(|s| Source::from_str(s).ok())
        .unwrap_or(Source::Imessage);
    let sender = normalize::sender_id(&sender_raw.unwrap_or_default());
    Some(RawMessage {
        source,
        sender,
        received_at,
        body: text,
    })
}

fn map_open_error(e: &rusqlite::Error) -> OtpError {
    match e {
        rusqlite::Error::SqliteFailure(err, _)
            if err.code == rusqlite::ErrorCode::PermissionDenied =>
        {
            OtpError::AccessDenied
        }
        _ => OtpError::MessagesDbUnavailable,
    }
}
