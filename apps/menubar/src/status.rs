#![forbid(unsafe_code)]

//! Status file model and atomic read/write for the menu-bar app.
//!
//! The status file lives at `~/.config/otp-agent/status.json`.  Writers
//! follow a read-merge-write protocol with a unique temp file + atomic
//! rename so readers always observe a consistent snapshot
//! (docs/decisions/menu-bar.md).

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::{fs, process};

/// Per-source access state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessState {
    Ok,
    Denied,
    Unavailable,
}

impl AccessState {
    /// The word the menu shows for this state.
    pub fn as_display(&self) -> &'static str {
        match self {
            AccessState::Ok => "ok",
            AccessState::Denied => "denied",
            AccessState::Unavailable => "unavailable",
        }
    }
}

/// Access-state snapshot written by the tray app on each probe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessBlock {
    pub messages: AccessState,
    pub mail: AccessState,
    pub gmail: GmailState,
    /// Unix epoch second of the probe.
    pub probed_at: i64,
}

/// Gmail status derived from config — no network probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GmailState {
    Ok,
    Unavailable,
    NotConfigured,
}

impl GmailState {
    /// The word the menu shows for this state.
    pub fn as_display(&self) -> &'static str {
        match self {
            GmailState::Ok => "ok",
            GmailState::Unavailable => "unavailable",
            GmailState::NotConfigured => "not configured",
        }
    }
}

/// The complete status document, persisted atomically.
///
/// Serde drops unknown fields: when the host becomes a writer and adds one,
/// the merge must preserve it or the next read-merge-write erases it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatusDoc {
    #[serde(default)]
    pub access: Option<AccessBlock>,
    #[serde(default)]
    pub host_last_seen_at: Option<i64>,
    #[serde(default)]
    pub last_retrieval: Option<RetrievalMeta>,
}

/// Per-retrieval metadata written by the host (future).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetrievalMeta {
    pub domain: String,
    pub source: String,
    pub candidate_count: usize,
    pub ok: bool,
    pub at: i64,
}

/// Read the current status document.  Returns a default-constructed
/// (all `None`) document when the file is absent or unreadable.
pub fn read() -> StatusDoc {
    read_at(&status_path())
}

/// Read the status document at `path`; a missing file is normal on first
/// launch, a corrupt one is logged.
fn read_at(path: &Path) -> StatusDoc {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(doc) => doc,
            Err(e) => {
                eprintln!(
                    "menubar: status file {} is corrupt ({e}), showing unknown",
                    path.display()
                );
                StatusDoc::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => StatusDoc::default(),
        Err(e) => {
            eprintln!("menubar: cannot read status file {}: {e}", path.display());
            StatusDoc::default()
        }
    }
}

/// Write the tray-owned access block into the status file via
/// read-merge-write under a unique temp file name.
pub fn write_access(block: &AccessBlock) {
    write_access_at(block, &status_path());
}

/// Read-merge-write `block` into the file at `path`.  Only the `access`
/// field is owned by the tray; other writers' fields survive the merge.
fn write_access_at(block: &AccessBlock, path: &Path) {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));

    if let Err(e) = fs::create_dir_all(dir) {
        eprintln!("menubar: cannot create config dir {}: {e}", dir.display());
        return;
    }

    let mut doc = read_at(path);
    doc.access = Some(block.clone());

    let json = match serde_json::to_string(&doc) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("menubar: status serialization error: {e}");
            return;
        }
    };

    atomic_write(path, &json);
}

/// Write `json` to `path` atomically: unique temp file, rename into place.
fn atomic_write(path: &Path, json: &str) {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = temp_path(dir);
    // The decision requires the status file to be owner-only (0600).
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp);
    let mut file = match opened {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "menubar: cannot create status temp file {}: {e}",
                tmp.display()
            );
            let _ = fs::remove_file(&tmp);
            return;
        }
    };
    if let Err(e) = file.write_all(json.as_bytes()) {
        eprintln!(
            "menubar: cannot write status temp file {}: {e}",
            tmp.display()
        );
        let _ = fs::remove_file(&tmp);
        return;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        eprintln!(
            "menubar: cannot rename status temp file {} → {}: {e}",
            tmp.display(),
            path.display()
        );
        let _ = fs::remove_file(&tmp);
    }
}

/// Probe file access for `chat.db` and return an `AccessState`.
pub fn probe_messages(db_path: &str) -> AccessState {
    probe_file(db_path)
}

/// Probe access to the Mail store directory.
pub fn probe_mail(mail_root: &str) -> AccessState {
    let path = expand_path(mail_root);
    if !path.is_dir() {
        return AccessState::Unavailable;
    }
    // Test read access by trying to list the directory.
    match fs::read_dir(&path) {
        Ok(_) => AccessState::Ok,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => AccessState::Denied,
        Err(_) => AccessState::Unavailable,
    }
}

fn probe_file(raw: &str) -> AccessState {
    let path = expand_path(raw);
    if !path.exists() {
        return AccessState::Unavailable;
    }
    match fs::File::open(&path) {
        Ok(_) => AccessState::Ok,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => AccessState::Denied,
        Err(_) => AccessState::Unavailable,
    }
}

pub(crate) fn expand_path(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn status_path() -> PathBuf {
    status_path_for(&std::env::var("HOME").unwrap_or_default())
}

/// The status file path under a given home directory (test seam).
fn status_path_for(home: &str) -> PathBuf {
    PathBuf::from(home).join(".config/otp-agent/status.json")
}

fn temp_path(dir: &Path) -> PathBuf {
    let pid = process::id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    dir.join(format!(".status.{pid}.{now}.tmp"))
}

/// **Safety guard:** the status document has no field that can hold an
/// OTP value.  This test asserts that property — the menu bar can never
/// display a code because its data model cannot store one.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_doc_has_no_code_field() {
        let doc = StatusDoc {
            access: Some(AccessBlock {
                messages: AccessState::Ok,
                mail: AccessState::Ok,
                gmail: GmailState::NotConfigured,
                probed_at: 1,
            }),
            host_last_seen_at: Some(2),
            last_retrieval: Some(RetrievalMeta {
                domain: "example.com".into(),
                source: "mail".into(),
                candidate_count: 3,
                ok: true,
                at: 2,
            }),
        };
        let json = serde_json::to_string(&doc).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        let flat = json.replace(char::is_whitespace, "");
        assert!(
            !flat.contains("\"code\""),
            "status JSON must not contain a code field"
        );
        let obj = parsed.as_object().unwrap();
        let allowed = ["access", "host_last_seen_at", "last_retrieval"];
        for key in obj.keys() {
            assert!(
                allowed.contains(&key.as_str()),
                "unexpected status field: {key}"
            );
        }
        let lr = doc.last_retrieval.as_ref().unwrap();
        assert!(!serde_json::to_string(lr).unwrap().contains("code"));
    }

    #[test]
    fn access_state_never_is_code() {
        for s in &[
            AccessState::Ok,
            AccessState::Denied,
            AccessState::Unavailable,
        ] {
            let text = s.as_display();
            assert!(!text.chars().all(|c| c.is_ascii_digit()));
            assert!(text.len() < 20);
        }
    }

    #[test]
    fn read_at_corrupt_file_returns_default() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("menubar_corrupt_test_{}_{}", process::id(), id));
        fs::create_dir_all(&dir).unwrap();
        let path = status_path_for(&dir.to_string_lossy());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "not json {{{").unwrap();

        let doc = read_at(&path);
        assert!(doc.access.is_none());
        assert!(doc.host_last_seen_at.is_none());
        assert!(doc.last_retrieval.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_access_preserves_fields_it_does_not_own() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("menubar_merge_test_{}_{}", process::id(), id));
        let path = status_path_for(&dir.to_string_lossy());
        fs::create_dir_all(path.parent().unwrap()).unwrap();

        // Seed a document written by another component (the host, later).
        let seeded = StatusDoc {
            access: None,
            host_last_seen_at: Some(123),
            last_retrieval: None,
        };
        fs::write(&path, serde_json::to_string(&seeded).unwrap()).unwrap();

        let block = AccessBlock {
            messages: AccessState::Ok,
            mail: AccessState::Denied,
            gmail: GmailState::NotConfigured,
            probed_at: 456,
        };
        write_access_at(&block, &path);

        let doc = read_at(&path);
        assert_eq!(doc.host_last_seen_at, Some(123));
        let access = doc.access.expect("access block written");
        assert_eq!(access.messages, AccessState::Ok);
        assert_eq!(access.mail, AccessState::Denied);

        let _ = fs::remove_dir_all(&dir);
    }
}
