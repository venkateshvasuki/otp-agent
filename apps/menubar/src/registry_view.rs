#![forbid(unsafe_code)]

//! Read-only view of the domain registry file for the menu bar.

use std::path::PathBuf;

/// One domain entry: hostname and its configured aliases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainEntry {
    pub hostname: String,
    pub aliases: Vec<String>,
}

/// The registry as seen by the menu (never edited, always re-read from disk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryView {
    /// Registry loaded; entries in file order.
    Loaded(Vec<DomainEntry>),
    /// No registry file, no `[domains]` table, or no entries.
    None,
    /// Present but unreadable or malformed.
    Error(String),
}

/// Load the registry view from `raw_path` (which may start with `~/`).
pub fn load(raw_path: &str) -> RegistryView {
    let path = expand_path(raw_path);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return RegistryView::None,
        Err(e) => return RegistryView::Error(format!("cannot read {}: {e}", path.display())),
    };

    let parsed: toml::Value = match toml::from_str(&text) {
        Ok(v) => v,
        Err(e) => return RegistryView::Error(e.to_string()),
    };

    let Some(domains) = parsed.get("domains").and_then(|d| d.as_table()) else {
        return RegistryView::None;
    };

    let mut entries = Vec::new();
    for (host, val) in domains {
        let aliases = val
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str())
            .map(str::to_string)
            .collect();
        entries.push(DomainEntry {
            hostname: host.clone(),
            aliases,
        });
    }

    if entries.is_empty() {
        RegistryView::None
    } else {
        RegistryView::Loaded(entries)
    }
}

fn expand_path(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_registry_path(name: &str, content: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "menubar_registry_{}_{}_{}",
            std::process::id(),
            name,
            id
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("domains.toml");
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn missing_file_is_none() {
        let view = load("/nonexistent/domains.toml");
        assert_eq!(view, RegistryView::None);
    }

    #[test]
    fn empty_table_is_none() {
        let path = temp_registry_path("empty", "[domains]\n");
        let view = load(path.to_str().unwrap());
        assert_eq!(view, RegistryView::None);
    }

    #[test]
    fn loads_entries_in_file_order() {
        let path = temp_registry_path(
            "valid",
            r#"[domains]
"accounts.example.com" = ["Example Inc", "example.com"]
"mybank.com" = ["MyBank", "mybank.com"]
"#,
        );
        let view = load(path.to_str().unwrap());
        match view {
            RegistryView::Loaded(entries) => {
                assert_eq!(entries.len(), 2);
                assert_eq!(entries[0].hostname, "accounts.example.com");
                assert_eq!(
                    entries[0].aliases,
                    vec!["Example Inc".to_string(), "example.com".to_string()]
                );
                assert_eq!(entries[1].hostname, "mybank.com");
            }
            other => panic!("expected Loaded, got {other:?}"),
        }
    }

    #[test]
    fn malformed_toml_is_error() {
        let path = temp_registry_path("bad", "not toml [[[");
        let view = load(path.to_str().unwrap());
        assert!(matches!(view, RegistryView::Error(_)));
    }
}
