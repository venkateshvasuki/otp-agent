#![forbid(unsafe_code)]

//! Read-only view of the domain registry file for the menu bar.

use otp_core::config::Config;
use otp_core::registry::DomainRegistry;

/// One domain entry: hostname and its configured aliases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainEntry {
    /// The registry key: a valid DNS hostname.
    pub hostname: String,
    /// Alias strings configured for the hostname, as the user wrote them.
    pub aliases: Vec<String>,
}

/// The registry as seen by the menu (never edited, always re-read from disk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryView {
    /// Registry loaded; entries in sorted key order.
    Loaded(Vec<DomainEntry>),
    /// No registry file, or an empty `[domains]` table with no entries.
    None,
    /// Present but unreadable or malformed.
    Error(String),
}

/// Load the registry view from `raw_path` (which may start with `~/`).
///
/// The engine's own loader validates the file first, so the menu can never
/// show a registry that `otp-core` would reject (fail closed).  The raw
/// text is then read once more for display so aliases appear as the user
/// wrote them.
pub fn load(raw_path: &str, cfg: &Config) -> RegistryView {
    let path = crate::status::expand_path(raw_path);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return RegistryView::None,
        Err(e) => return RegistryView::Error(format!("cannot read {}: {e}", path.display())),
    };

    if let Err(e) = DomainRegistry::load(&text, cfg) {
        return RegistryView::Error(e.to_string());
    }

    let parsed: toml::Value = match toml::from_str(&text) {
        Ok(v) => v,
        Err(e) => return RegistryView::Error(e.to_string()),
    };

    // The engine validation above guarantees `[domains]` is a table with
    // valid array-valued entries, so this branch is unreachable in practice;
    // keep it as a defensive guard rather than an unwrap.
    let Some(domains) = parsed.get("domains").and_then(|d| d.as_table()) else {
        return RegistryView::Error("missing [domains] table".to_string());
    };

    let entries: Vec<DomainEntry> = domains
        .iter()
        .map(|(host, val)| DomainEntry {
            hostname: host.clone(),
            aliases: val
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a.as_str())
                .map(str::to_string)
                .collect(),
        })
        .collect();

    if entries.is_empty() {
        RegistryView::None
    } else {
        RegistryView::Loaded(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> Config {
        Config::default()
    }

    /// Creates a temp dir with `domains.toml`; removed on drop.
    struct Temp {
        dir: std::path::PathBuf,
        file: std::path::PathBuf,
    }

    impl Temp {
        fn new(name: &str, content: &str) -> Self {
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
            let file = dir.join("domains.toml");
            std::fs::write(&file, content).unwrap();
            Temp { dir, file }
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn missing_file_is_none() {
        let view = load("/nonexistent/domains.toml", &test_cfg());
        assert_eq!(view, RegistryView::None);
    }

    #[test]
    fn empty_table_is_none() {
        let t = Temp::new("empty", "[domains]\n");
        let view = load(t.file.to_str().unwrap(), &test_cfg());
        assert_eq!(view, RegistryView::None);
    }

    #[test]
    fn loads_entries_in_sorted_key_order() {
        // Keys are chosen so file order differs from sorted (key) order.
        let t = Temp::new(
            "valid",
            r#"[domains]
"mybank.com" = ["MyBank", "mybank.com"]
"accounts.example.com" = ["Example Inc", "example.com"]
"#,
        );
        let view = load(t.file.to_str().unwrap(), &test_cfg());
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
        let t = Temp::new("bad", "not toml [[[");
        let view = load(t.file.to_str().unwrap(), &test_cfg());
        assert!(matches!(view, RegistryView::Error(_)));
    }

    #[test]
    fn broad_alias_rejected_by_engine_is_error() {
        let t = Temp::new("broad", "[domains]\n\"x.com\" = [\"code\"]\n");
        let view = load(t.file.to_str().unwrap(), &test_cfg());
        assert!(matches!(view, RegistryView::Error(_)));
    }

    #[test]
    fn non_array_value_is_error() {
        let t = Temp::new("nonarray", "[domains]\n\"x.com\" = \"oops\"\n");
        let view = load(t.file.to_str().unwrap(), &test_cfg());
        assert!(matches!(view, RegistryView::Error(_)));
    }
}
