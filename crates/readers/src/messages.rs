#![forbid(unsafe_code)]

//! Messages reader — reads chat.db (SQLite, read-only).

use chrono::Utc;
use otp_core::config::Config;
use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source, TimeWindow};
use rusqlite::OpenFlags;
use std::str::FromStr;

use crate::attributed_body;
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
/// Opens the database with `SQLITE_OPEN_READ_ONLY`. Probes the `message`
/// schema for an `attributedBody` column and decodes it when `text` is
/// NULL. Old databases store `date` in Apple-epoch seconds, newer ones in
/// nanoseconds. SQL bounds on the seconds-scale cutoff only; nanosecond
/// rows pass through eagerly and the exact window check runs per row
/// through `apple_epoch_to_utc`.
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
    // Defense-in-depth: the connection cannot write even if the flags fail.
    let _ = conn.execute_batch("PRAGMA query_only = ON");

    let has_attributed_body = table_has_column(&conn, "message", "attributedBody")
        .map_err(|_| OtpError::MessagesDbUnavailable)?;

    let now = Utc::now();
    let cutoff_unix = now.timestamp() - max_age_seconds as i64;
    let cutoff_apple = cutoff_unix - normalize::APPLE_EPOCH_SECONDS;
    let cutoff_apple_ns = cutoff_apple * normalize::NANOS_PER_SECOND;

    let query = if has_attributed_body {
        MESSAGES_SQL_WITH_BODY
    } else {
        MESSAGES_SQL_TEXT_ONLY
    };

    let mut stmt = conn
        .prepare(query)
        .map_err(|_| OtpError::MessagesDbUnavailable)?;
    let rows = stmt
        .query_map(
            rusqlite::named_params! {
                ":cutoff_s": cutoff_apple,
                ":cutoff_ns": cutoff_apple_ns,
                ":limit": cfg.messages_limit,
            },
            |row| {
                let text: Option<String> = row.get(0)?;
                let body: Option<Vec<u8>> = row.get(1)?;
                let service: Option<String> = row.get(2)?;
                let date: i64 = row.get(3)?;
                let sender_raw: Option<String> = row.get(4)?;
                Ok((text, body, service, date, sender_raw))
            },
        )
        .map_err(|_| OtpError::MessagesDbUnavailable)?;

    let mut messages = Vec::new();
    for row in rows {
        let (text, body, service, date, sender_raw) = match row {
            Ok(r) => r,
            Err(_) => continue,
        };
        if let Some(msg) = row_to_message(text, body, service, date, sender_raw, cfg, cutoff_unix) {
            messages.push(msg);
        }
    }

    Ok(messages)
}

const MESSAGES_SQL_WITH_BODY: &str = "
    SELECT m.text, m.attributedBody, m.service, m.date, h.uncanonicalized_id
    FROM message m
    LEFT JOIN handle h ON m.handle_id = h.ROWID
    WHERE m.is_from_me = 0
      AND (m.text IS NOT NULL OR m.attributedBody IS NOT NULL)
      AND (m.date >= :cutoff_s OR m.date >= :cutoff_ns)
    ORDER BY m.date DESC
    LIMIT :limit
";

const MESSAGES_SQL_TEXT_ONLY: &str = "
    SELECT m.text, NULL, m.service, m.date, h.uncanonicalized_id
    FROM message m
    LEFT JOIN handle h ON m.handle_id = h.ROWID
    WHERE m.is_from_me = 0
      AND m.text IS NOT NULL
      AND (m.date >= :cutoff_s OR m.date >= :cutoff_ns)
    ORDER BY m.date DESC
    LIMIT :limit
";

/// Returns true when `table` has a column whose name matches `column`
/// case-insensitively.
fn table_has_column(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let names = stmt.query_map([table], |row| row.get::<_, String>(0))?;
    for name in names {
        if name?.eq_ignore_ascii_case(column) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn row_to_message(
    text: Option<String>,
    body_blob: Option<Vec<u8>>,
    service: Option<String>,
    date: i64,
    sender_raw: Option<String>,
    cfg: &Config,
    cutoff_unix: i64,
) -> Option<RawMessage> {
    let received_at = normalize::apple_epoch_to_utc(date, cfg.ns_threshold)?.timestamp();
    // The SQL cutoffs are best-effort; this per-row check cannot be bypassed.
    if received_at < cutoff_unix {
        return None;
    }
    let body = match text {
        Some(t) => t,
        None => attributed_body::decode_attributed_body(body_blob.as_deref()?)?,
    };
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
        body,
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
