#![forbid(unsafe_code)]

//! Domain registry mapping hostnames to known sender/brand aliases.

use std::collections::HashMap;

use crate::config::Config;

/// Errors that can occur while loading the domain registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The JSON text is malformed.
    InvalidJson(String),
    /// The JSON is valid but does not match the expected shape.
    InvalidShape(String),
    /// An alias is a reserved broad word.
    BroadAliasRejected(String),
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegistryError::InvalidJson(msg) => write!(f, "invalid registry JSON: {msg}"),
            RegistryError::InvalidShape(msg) => write!(f, "invalid registry shape: {msg}"),
            RegistryError::BroadAliasRejected(alias) => {
                write!(f, "broad alias rejected: {alias}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Normalize a hostname: lowercase, strip trailing dot, drop port.
fn normalize_host(host: &str) -> String {
    let lower = host.to_lowercase();
    let without_port = match lower.find(':') {
        Some(pos) => &lower[..pos],
        None => &lower,
    };
    without_port.trim_end_matches('.').to_string()
}

/// Extract the domain part from an email address (the last `@` segment).
/// Returns `None` when the string does not contain `@`.
fn extract_email_domain(email: &str) -> Option<&str> {
    if !email.contains('@') {
        return None;
    }
    email.rsplit('@').next()
}

/// A user-editable mapping from website hostnames to sender aliases.
#[derive(Debug, Clone, Default)]
pub struct DomainRegistry {
    domains: HashMap<String, Vec<String>>,
}

impl DomainRegistry {
    /// Load the registry from a JSON string matching design §4.
    ///
    /// The JSON must have a top-level `"domains"` object whose keys are
    /// hostnames and values are arrays of alias strings.  Hostnames are
    /// normalized (lowercase, trailing dot and port stripped) on load.
    /// Broad aliases such as "code" or "login" are rejected.
    pub fn load(json: &str, cfg: &Config) -> Result<Self, RegistryError> {
        let parsed: serde_json::Value =
            serde_json::from_str(json).map_err(|e| RegistryError::InvalidJson(e.to_string()))?;

        let domains_obj = parsed
            .get("domains")
            .and_then(|v| v.as_object())
            .ok_or_else(|| {
                RegistryError::InvalidShape(
                    "missing or not an object: top-level 'domains' key".into(),
                )
            })?;

        let mut domains: HashMap<String, Vec<String>> = HashMap::new();

        for (key, val) in domains_obj {
            let normalized_key = normalize_host(key);

            let aliases = val.as_array().ok_or_else(|| {
                RegistryError::InvalidShape(format!("aliases for '{key}' must be an array"))
            })?;

            let mut normalized_aliases: Vec<String> = Vec::new();
            for alias in aliases {
                let alias_str = alias
                    .as_str()
                    .ok_or_else(|| RegistryError::InvalidShape("alias must be a string".into()))?;

                let alias_trimmed = alias_str.trim();
                if alias_trimmed.is_empty() {
                    return Err(RegistryError::InvalidShape(
                        "alias must not be empty or whitespace".into(),
                    ));
                }

                let alias_lower = alias_trimmed.to_lowercase();

                if cfg.broad_aliases.iter().any(|a| a == &alias_lower) {
                    return Err(RegistryError::BroadAliasRejected(alias_trimmed.to_string()));
                }

                normalized_aliases.push(alias_lower);
            }

            if normalized_aliases.is_empty() {
                return Err(RegistryError::InvalidShape(format!(
                    "domain '{key}' has no aliases"
                )));
            }

            if normalized_key.is_empty() {
                return Err(RegistryError::InvalidShape(format!(
                    "domain key '{key}' normalizes to empty"
                )));
            }

            domains.insert(normalized_key, normalized_aliases);
        }

        Ok(DomainRegistry { domains })
    }

    /// Looks up the aliases for a given domain (normalized before lookup).
    pub fn lookup(&self, domain: &str) -> Option<&[String]> {
        let normalized = normalize_host(domain);
        self.domains.get(&normalized).map(|v| v.as_slice())
    }

    /// Check whether a sender identifier matches any of the configured aliases.
    ///
    /// `sender` is a bare email address (e.g. `"noreply@example.com"`) or an
    /// SMS sender ID (e.g. `"Example Security"`).  When `sender` contains `@`,
    /// the domain is extracted, normalized (case, port, trailing dot), and
    /// matched only by exact equality or dot-boundary subdomain of the alias.
    /// For non-email senders the match is case-insensitive containment.
    ///
    /// Aliases are compared case-insensitively; callers may pass mixed-case
    /// aliases and they will still match correctly.
    pub fn alias_matches(sender: &str, aliases: &[String]) -> bool {
        let sender_lower = sender.to_lowercase();

        if let Some(domain) = extract_email_domain(&sender_lower) {
            let normalized = normalize_host(domain);
            for alias in aliases {
                let a_lower = alias.to_lowercase();
                if normalized == a_lower {
                    return true;
                }
                // dot-boundary subdomain: "mail.example.com" ends with ".example.com"
                // Only dot-bearing aliases match via suffix to avoid a
                // dotless alias like "com" becoming a TLD wildcard.
                if a_lower.contains('.') {
                    if let Some(rest) = normalized.strip_suffix(&a_lower) {
                        if rest.ends_with('.') {
                            return true;
                        }
                    }
                }
            }
            return false;
        }

        // Non-email sender: containment
        for alias in aliases {
            if sender_lower.contains(&alias.to_lowercase()) {
                return true;
            }
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> Config {
        Config::default()
    }

    // -- normalize_host ---------------------------------------------------

    #[test]
    fn normalize_lowercases() {
        assert_eq!(normalize_host("Example.COM"), "example.com");
    }

    #[test]
    fn normalize_strips_trailing_dot() {
        assert_eq!(normalize_host("example.com."), "example.com");
    }

    #[test]
    fn normalize_drops_port() {
        assert_eq!(normalize_host("example.com:443"), "example.com");
    }

    #[test]
    fn normalize_port_and_trailing_dot() {
        assert_eq!(normalize_host("Example.COM:443."), "example.com");
    }

    // -- load -------------------------------------------------------------

    #[test]
    fn load_valid_registry() {
        let cfg = test_cfg();
        let json = r#"{
            "domains": {
                "accounts.example.com": ["Example", "example.com"],
                "login.example.org": ["Example Org", "example.org"]
            }
        }"#;
        let reg = DomainRegistry::load(json, &cfg).unwrap();
        assert_eq!(
            reg.lookup("accounts.example.com").unwrap(),
            &["example".to_string(), "example.com".to_string()]
        );
        assert_eq!(
            reg.lookup("login.example.org").unwrap(),
            &["example org".to_string(), "example.org".to_string()]
        );
    }

    #[test]
    fn load_rejects_broad_alias_code() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":["code"]}}"#;
        let err = DomainRegistry::load(json, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected(_)));
    }

    #[test]
    fn load_rejects_broad_alias_login() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":["login"]}}"#;
        let err = DomainRegistry::load(json, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected(_)));
    }

    #[test]
    fn load_rejects_broad_alias_verify() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":["verify"]}}"#;
        let err = DomainRegistry::load(json, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected(_)));
    }

    #[test]
    fn load_rejects_missing_domains_key() {
        let cfg = test_cfg();
        let json = r#"{}"#;
        assert!(DomainRegistry::load(json, &cfg).is_err());
    }

    #[test]
    fn load_rejects_aliases_not_array() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":"not-an-array"}}"#;
        assert!(DomainRegistry::load(json, &cfg).is_err());
    }

    #[test]
    fn load_rejects_empty_aliases() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":[]}}"#;
        assert!(DomainRegistry::load(json, &cfg).is_err());
    }

    #[test]
    fn load_rejects_empty_string_alias() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":[""]}}"#;
        assert!(DomainRegistry::load(json, &cfg).is_err());
    }

    #[test]
    fn load_rejects_whitespace_alias() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"x.com":[" "]}}"#;
        assert!(DomainRegistry::load(json, &cfg).is_err());
    }

    #[test]
    fn load_rejects_invalid_json() {
        let cfg = test_cfg();
        assert!(DomainRegistry::load("not json", &cfg).is_err());
    }

    // -- lookup -----------------------------------------------------------

    #[test]
    fn lookup_exact_match() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"accounts.example.com":["Example"]}}"#;
        let reg = DomainRegistry::load(json, &cfg).unwrap();
        assert!(reg.lookup("accounts.example.com").is_some());
    }

    #[test]
    fn lookup_normalized_match() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"accounts.example.com":["Example"]}}"#;
        let reg = DomainRegistry::load(json, &cfg).unwrap();
        // Case, port, trailing dot — all normalized away
        assert!(reg.lookup("ACCOUNTS.EXAMPLE.COM:443.").is_some());
        assert!(reg.lookup("accounts.example.com.:80").is_some());
    }

    #[test]
    fn lookup_unknown_domain() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"accounts.example.com":["Example"]}}"#;
        let reg = DomainRegistry::load(json, &cfg).unwrap();
        assert!(reg.lookup("other.com").is_none());
    }

    #[test]
    fn lookup_empty_domain() {
        let cfg = test_cfg();
        let json = r#"{"domains":{"accounts.example.com":["Example"]}}"#;
        let reg = DomainRegistry::load(json, &cfg).unwrap();
        assert!(reg.lookup("").is_none());
    }

    // -- alias_matches ----------------------------------------------------

    #[test]
    fn alias_exact_match() {
        let aliases = vec!["example.com".to_string()];
        assert!(DomainRegistry::alias_matches("example.com", &aliases));
    }

    #[test]
    fn alias_case_insensitive() {
        let aliases = vec!["example.com".to_string()];
        assert!(DomainRegistry::alias_matches("Example.COM", &aliases));
    }

    #[test]
    fn alias_subdomain_match() {
        let aliases = vec!["example.com".to_string()];
        assert!(DomainRegistry::alias_matches(
            "noreply.example.com",
            &aliases
        ));
    }

    #[test]
    fn alias_email_domain_exact() {
        let aliases = vec!["example.com".to_string()];
        assert!(DomainRegistry::alias_matches(
            "noreply@example.com",
            &aliases
        ));
    }

    #[test]
    fn alias_email_domain_subdomain() {
        let aliases = vec!["example.com".to_string()];
        assert!(DomainRegistry::alias_matches(
            "no-reply@mail.example.com",
            &aliases
        ));
    }

    #[test]
    fn alias_brand_substring() {
        let aliases = vec!["example".to_string()];
        assert!(DomainRegistry::alias_matches("Example Security", &aliases));
    }

    #[test]
    fn alias_no_match() {
        let aliases = vec!["example.com".to_string()];
        assert!(!DomainRegistry::alias_matches("other.com", &aliases));
    }

    #[test]
    fn alias_no_match_unrelated_sender() {
        let aliases = vec!["example.com".to_string()];
        assert!(!DomainRegistry::alias_matches("phish@evil.com", &aliases));
    }

    #[test]
    fn alias_empty_aliases() {
        let aliases: Vec<String> = vec![];
        assert!(!DomainRegistry::alias_matches("example.com", &aliases));
    }

    #[test]
    fn alias_exact_match_with_alias_lowercase() {
        // Aliases are stored lowercased; sender is mixed case
        let aliases = vec!["example org".to_string()];
        assert!(DomainRegistry::alias_matches("Example Org", &aliases));
    }
}
