#![forbid(unsafe_code)]

//! Host-side status file updates: records host freshness and retrieval metadata.

use otp_core::types::RetrievalOutcome;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Expand a leading `~/` to the user's home directory.
fn expand_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return home + "/" + rest;
        }
    }
    path.to_string()
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Record host contact and, on a sourced outcome, retrieval metadata.
pub fn record_retrieval(status_path: &str, domain: &str, outcome: &RetrievalOutcome) {
    let path = PathBuf::from(expand_path(status_path));
    let mut doc = read_doc(&path);
    doc["host_last_seen_at"] = serde_json::json!(now_epoch());
    if let Some(source) = outcome.source {
        doc["last_retrieval"] = serde_json::json!({
            "domain": domain,
            "source": source,
            "candidate_count": usize::from(outcome.ok),
            "ok": outcome.ok,
            "at": now_epoch(),
        });
    }
    atomic_write(&path, &doc.to_string());
}

fn read_doc(path: &Path) -> serde_json::Value {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| serde_json::json!({})),
        Err(_) => serde_json::json!({}),
    }
}

fn atomic_write(path: &Path, json: &str) {
    let dir = match path.parent() {
        Some(d) => d,
        None => return,
    };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = dir.join(format!(".status.{}.{nanos}.tmp", std::process::id()));
    let opened = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp);
    let mut file = match opened {
        Ok(f) => f,
        Err(_) => return,
    };
    if file.write_all(json.as_bytes()).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use otp_core::types::Source;

    #[test]
    fn record_preserves_existing_fields_and_never_writes_code() {
        let dir = std::env::temp_dir().join(format!(
            "otp_host_status_test_{}_{}",
            std::process::id(),
            now_epoch()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("status.json");
        let seed = serde_json::json!({
            "access": {
                "messages": "ok",
                "mail": "denied",
                "gmail": "not_configured",
                "probed_at": 1
            },
            "custom": 42
        });
        std::fs::write(&path, seed.to_string()).unwrap();

        let outcome = RetrievalOutcome::success("654321".into(), Some(Source::Mail));
        record_retrieval(path.to_str().unwrap(), "accounts.example.com", &outcome);

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("654321"));
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["access"]["messages"], "ok");
        assert_eq!(doc["custom"], 42);
        assert!(doc["host_last_seen_at"].is_i64());
        assert_eq!(doc["last_retrieval"]["domain"], "accounts.example.com");
        assert_eq!(doc["last_retrieval"]["source"], "mail");
        assert_eq!(doc["last_retrieval"]["candidate_count"], 1);
        assert_eq!(doc["last_retrieval"]["ok"], true);
        assert!(doc["last_retrieval"]["at"].is_i64());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
