#![forbid(unsafe_code)]

//! Domain registry mapping hostnames to known sender/brand aliases.

use std::collections::HashMap;

use crate::config::Config;

/// Errors that can occur while loading the domain registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The TOML text is malformed.
    Malformed(String),
    /// The TOML is valid but does not match the expected shape.
    InvalidShape { msg: String, line: Option<usize> },
    /// An alias is a reserved broad word.
    BroadAliasRejected { alias: String, line: Option<usize> },
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RegistryError::Malformed(msg) => write!(f, "invalid registry TOML: {msg}"),
            RegistryError::InvalidShape { msg, line } => {
                if let Some(l) = line {
                    write!(f, "invalid registry shape at line {l}: {msg}")
                } else {
                    write!(f, "invalid registry shape: {msg}")
                }
            }
            RegistryError::BroadAliasRejected { alias, line } => {
                if let Some(l) = line {
                    write!(f, "broad alias rejected at line {l}: {alias}")
                } else {
                    write!(f, "broad alias rejected: {alias}")
                }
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

/// Build a map from TOML keys within `[domains]` to their approximate line
/// number. Also maps `"key:value"` pairs to the line of the value within
/// an array of strings.
fn build_line_map(toml_str: &str) -> std::collections::HashMap<String, usize> {
    let (map, _) = toml_str.lines().enumerate().fold(
        (HashMap::new(), None::<String>),
        |(map, current_domain), (idx, line)| {
            let line_no = idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return (map, current_domain);
            }
            // Any table header ends the current domain's value context.
            if trimmed.starts_with('[') {
                return (map, None);
            }
            if let Some(domain_key) = extract_toml_key(trimmed) {
                let map = map
                    .into_iter()
                    .chain(std::iter::once((domain_key.clone(), line_no)))
                    .collect();
                return (map, Some(domain_key));
            }
            match current_domain {
                Some(current) => {
                    let stripped = trimmed.trim_start_matches(',').trim().trim_end_matches(',');
                    match strip_toml_string(stripped) {
                        Some(val) if val != "]" && val != "[" => {
                            let map = map
                                .into_iter()
                                .chain(std::iter::once((format!("{}:{}", current, val), line_no)))
                                .collect();
                            (map, Some(current))
                        }
                        _ => (map, Some(current)),
                    }
                }
                None => (map, None),
            }
        },
    );
    map
}

/// If `line` is a TOML key = value line, return the key.
fn extract_toml_key(line: &str) -> Option<String> {
    let line = line.trim();
    if let Some(eq) = line.find('=') {
        let key = line[..eq].trim();
        // Strip surrounding quotes
        Some(strip_toml_string(key).unwrap_or(key).to_string())
    } else {
        None
    }
}

/// Strip matching double or single quotes from a TOML string value.
/// Also strips a trailing comma from array values.
fn strip_toml_string(s: &str) -> Option<&str> {
    let s = s.trim();
    // Strip trailing comma from array values
    let s = s.strip_suffix(',').unwrap_or(s);
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        return Some(&s[1..s.len() - 1]);
    }
    if !s.starts_with('"')
        && !s.starts_with('\'')
        && !s.contains('=')
        && !s.starts_with('[')
        && s != "]"
        && s != "["
    {
        return Some(s);
    }
    None
}

/// Validate one `[domains]` entry and return its normalized aliases.
fn load_entry(
    key: &str,
    val: &toml::Value,
    line_map: &HashMap<String, usize>,
    cfg: &Config,
) -> Result<Vec<String>, RegistryError> {
    let key_line = line_map.get(key).copied();

    let aliases = val.as_array().ok_or_else(|| RegistryError::InvalidShape {
        msg: format!("aliases for '{key}' must be an array"),
        line: key_line,
    })?;

    let normalized_aliases: Vec<String> = aliases
        .iter()
        .map(|alias| {
            let alias_str = alias.as_str().ok_or_else(|| RegistryError::InvalidShape {
                msg: "alias must be a string".into(),
                line: key_line,
            })?;

            let alias_trimmed = alias_str.trim();
            if alias_trimmed.is_empty() {
                return Err(RegistryError::InvalidShape {
                    msg: "alias must not be empty or whitespace".into(),
                    line: key_line,
                });
            }

            let alias_lower = alias_trimmed.to_lowercase();

            if cfg.broad_aliases.iter().any(|a| a == &alias_lower) {
                let alias_line = line_map
                    .get(&format!("{}:{}", key, alias_trimmed))
                    .copied()
                    .or(key_line);
                return Err(RegistryError::BroadAliasRejected {
                    alias: alias_trimmed.to_string(),
                    line: alias_line,
                });
            }

            Ok(alias_lower)
        })
        .collect::<Result<Vec<_>, RegistryError>>()?;

    if normalized_aliases.is_empty() {
        return Err(RegistryError::InvalidShape {
            msg: format!("domain '{key}' has no aliases"),
            line: key_line,
        });
    }

    if normalize_host(key).is_empty() {
        return Err(RegistryError::InvalidShape {
            msg: format!("domain key '{key}' normalizes to empty"),
            line: key_line,
        });
    }

    Ok(normalized_aliases)
}

/// Whole-word match: `needle` appears in `haystack` surrounded by
/// non-alphanumeric boundaries (or at start/end of `haystack`).
/// Both are already lowercased.
fn whole_word_match(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    std::iter::successors(haystack.find(needle), |&abs_pos| {
        // Advance past one whole char so overlapping occurrences still match.
        let next = abs_pos + haystack[abs_pos..].chars().next().map_or(1, char::len_utf8);
        haystack[next..].find(needle).map(|pos| next + pos)
    })
    .any(|abs_pos| {
        let end = abs_pos + needle.len();
        let left_boundary =
            abs_pos == 0 || !haystack.as_bytes()[abs_pos - 1].is_ascii_alphanumeric();
        let right_boundary =
            end == haystack.len() || !haystack.as_bytes()[end].is_ascii_alphanumeric();
        left_boundary && right_boundary
    })
}

/// A user-editable mapping from website hostnames to sender aliases.
#[derive(Debug, Clone, Default)]
pub struct DomainRegistry {
    domains: HashMap<String, Vec<String>>,
}

impl DomainRegistry {
    /// Load the registry from a TOML string.
    ///
    /// The TOML must have a `[domains]` table whose keys are
    /// hostnames and values are arrays of alias strings.  Hostnames are
    /// normalized (lowercase, trailing dot and port stripped) on load.
    /// Broad aliases such as "code" or "login" are rejected.
    ///
    /// Errors include approximate line numbers when the TOML position
    /// can be determined.
    pub fn load(toml_str: &str, cfg: &Config) -> Result<Self, RegistryError> {
        let parsed: toml::Value =
            toml::from_str(toml_str).map_err(|e| RegistryError::Malformed(e.to_string()))?;

        let domains_obj = parsed
            .get("domains")
            .and_then(|v| v.as_table())
            .ok_or_else(|| RegistryError::InvalidShape {
                msg: "missing or not a table: [domains] section".into(),
                line: None,
            })?;

        let line_map = build_line_map(toml_str);

        let domains: HashMap<String, Vec<String>> = domains_obj
            .iter()
            .map(|(key, val)| Ok((normalize_host(key), load_entry(key, val, &line_map, cfg)?)))
            .collect::<Result<_, RegistryError>>()?;

        Ok(DomainRegistry { domains })
    }

    /// Looks up the aliases for a given domain (normalized before lookup).
    pub fn lookup(&self, domain: &str) -> Option<&[String]> {
        let normalized = normalize_host(domain);
        self.domains.get(&normalized).map(|v| v.as_slice())
    }

    /// Number of domain entries in the registry.
    pub fn len(&self) -> usize {
        self.domains.len()
    }

    /// Returns true when the registry has no entries.
    pub fn is_empty(&self) -> bool {
        self.domains.is_empty()
    }

    /// Check whether a sender identifier matches any of the configured aliases.
    ///
    /// `sender` is a bare email address (e.g. `"noreply@example.com"`) or an
    /// SMS sender ID (e.g. `"Example Security"`).  When `sender` contains `@`,
    /// the domain is extracted, normalized (case, port, trailing dot), and
    /// matched only by exact equality or dot-boundary subdomain of the alias.
    /// For non-email senders the match is whole-word on alphanumeric
    /// boundaries (case-insensitive).
    ///
    /// Aliases are assumed already lowercased (as stored by `load_entry`).
    pub fn alias_matches(sender: &str, aliases: &[String]) -> bool {
        let sender_lower = sender.to_lowercase();

        if let Some(domain) = extract_email_domain(&sender_lower) {
            let normalized = normalize_host(domain);
            return aliases.iter().any(|alias| {
                normalized == *alias
                    || (alias.contains('.')
                        && normalized
                            .strip_suffix(alias.as_str())
                            .is_some_and(|rest| rest.ends_with('.')))
            });
        }

        // Non-email sender: whole-word match on alphanumeric boundaries
        aliases
            .iter()
            .any(|alias| whole_word_match(&sender_lower, alias))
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
        let toml = r#"[domains]
"accounts.example.com" = ["Example", "example.com"]
"login.example.org" = ["Example Org", "example.org"]
"#;
        let reg = DomainRegistry::load(toml, &cfg).unwrap();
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
        let toml = r#"[domains]
"x.com" = ["code"]
"#;
        let err = DomainRegistry::load(toml, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
    }

    #[test]
    fn load_rejects_broad_alias_login() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = ["login"]
"#;
        let err = DomainRegistry::load(toml, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
    }

    #[test]
    fn load_rejects_broad_alias_verify() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = ["verify"]
"#;
        let err = DomainRegistry::load(toml, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::BroadAliasRejected { .. }));
    }

    #[test]
    fn load_rejects_missing_domains_key() {
        let cfg = test_cfg();
        let toml = "";
        assert!(DomainRegistry::load(toml, &cfg).is_err());
    }

    #[test]
    fn load_rejects_aliases_not_array() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = "not-an-array"
"#;
        let err = DomainRegistry::load(toml, &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::InvalidShape { .. }));
    }

    #[test]
    fn load_rejects_empty_aliases() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = []
"#;
        assert!(DomainRegistry::load(toml, &cfg).is_err());
    }

    #[test]
    fn load_rejects_empty_string_alias() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = [""]
"#;
        assert!(DomainRegistry::load(toml, &cfg).is_err());
    }

    #[test]
    fn load_rejects_whitespace_alias() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"x.com" = [" "]
"#;
        assert!(DomainRegistry::load(toml, &cfg).is_err());
    }

    #[test]
    fn load_rejects_invalid_toml() {
        let cfg = test_cfg();
        let err = DomainRegistry::load("not toml [", &cfg).unwrap_err();
        assert!(matches!(err, RegistryError::Malformed(_)));
    }

    // -- lookup -----------------------------------------------------------

    #[test]
    fn lookup_exact_match() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
        let reg = DomainRegistry::load(toml, &cfg).unwrap();
        assert!(reg.lookup("accounts.example.com").is_some());
    }

    #[test]
    fn lookup_normalized_match() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
        let reg = DomainRegistry::load(toml, &cfg).unwrap();
        // Case, port, trailing dot — all normalized away
        assert!(reg.lookup("ACCOUNTS.EXAMPLE.COM:443.").is_some());
        assert!(reg.lookup("accounts.example.com.:80").is_some());
    }

    #[test]
    fn lookup_unknown_domain() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
        let reg = DomainRegistry::load(toml, &cfg).unwrap();
        assert!(reg.lookup("other.com").is_none());
    }

    #[test]
    fn lookup_empty_domain() {
        let cfg = test_cfg();
        let toml = r#"[domains]
"accounts.example.com" = ["Example"]
"#;
        let reg = DomainRegistry::load(toml, &cfg).unwrap();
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
    fn alias_brand_whole_word() {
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
