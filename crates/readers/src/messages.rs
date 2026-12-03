#![forbid(unsafe_code)]

//! Messages reader — reads chat.db (SQLite, read-only).

use chrono::Utc;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, Source};
use rusqlite::{params, OpenFlags};

use crate::normalize;

/// Queries recent inbound iMessage/SMS messages from `chat.db`.
///
/// Opens the database with `SQLITE_OPEN_READ_ONLY`. Returns rows where
/// `is_from_me = 0`, `text` is not NULL, and the timestamp falls within
/// `max_age_seconds` of now. Rows with a NULL `text` are skipped and handled
/// by the attributed-body decoder.
pub fn query_messages(db_path: &str, max_age_seconds: u64) -> Result<Vec<RawMessage>, OtpError> {
    if !std::path::Path::new(db_path).exists() {
        return Err(OtpError::MessagesDbUnavailable);
    }

    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(db_path, flags).map_err(map_open_error)?;

    let query = "
        SELECT m.text, m.service, m.date, h.uncanonicalized_id
        FROM message m
        JOIN handle h ON m.handle_id = h.ROWID
        WHERE m.is_from_me = 0
          AND m.text IS NOT NULL
        ORDER BY m.date DESC
        LIMIT 50
    ";

    let mut stmt = conn
        .prepare(query)
        .map_err(|_| OtpError::MessagesDbUnavailable)?;
    let rows = stmt
        .query_map(params![], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|_| OtpError::MessagesDbUnavailable)?;

    let cutoff = Utc::now().timestamp() - max_age_seconds as i64;
    let mut messages = Vec::new();

    for row in rows {
        let (text, service, date, sender) = row.map_err(|_| OtpError::MessagesDbUnavailable)?;
        let received_at = normalize::apple_epoch_to_utc(date)
            .map(|dt| dt.timestamp())
            .unwrap_or(0);
        if received_at < cutoff {
            continue;
        }
        let source = if service == "SMS" {
            Source::Sms
        } else {
            Source::Imessage
        };
        messages.push(RawMessage {
            source,
            sender: normalize::sender_id(&sender),
            received_at,
            body: text,
        });
    }

    Ok(messages)
}

fn map_open_error(e: rusqlite::Error) -> OtpError {
    match &e {
        rusqlite::Error::SqliteFailure(err, _)
            if err.code == rusqlite::ErrorCode::PermissionDenied =>
        {
            OtpError::AccessDenied
        }
        _ => OtpError::MessagesDbUnavailable,
    }
}
