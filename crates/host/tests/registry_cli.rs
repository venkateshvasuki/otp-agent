#![forbid(unsafe_code)]

use otp_core::config::Config;
use otp_host::cli::{execute_validate, ValidateArgs};

fn cfg() -> Config {
    Config::default()
}

fn fixture_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml").to_owned()
}

/// Write `content` to a named temp registry, validate it, then clean up.
// Helper I/O: panicking on failure is the point.
#[allow(clippy::unwrap_used)]
fn validate_content(name: &str, content: &str) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("otp_test_{name}_{}.toml", std::process::id()));
    std::fs::write(&tmp, content).unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);
    result
}

// -- valid registry --------------------------------------------------------

#[test]
fn validate_valid_registry() {
    let args = ValidateArgs {
        path: fixture_path(),
    };
    let result = execute_validate(&args, &cfg());
    assert!(result.is_ok(), "expected valid registry, got {:?}", result);
}

// -- missing file ----------------------------------------------------------

#[test]
fn validate_world_writable_registry_reports_error() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = std::env::temp_dir().join(format!("otp_test_writable_{}.toml", std::process::id()));
    std::fs::write(&tmp, "[domains]\n\"x.com\" = [\"Example\"]\n").unwrap();
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o666)).unwrap();
    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("cannot read"));
}

#[test]
fn validate_missing_file_reports_error() {
    let args = ValidateArgs {
        path: "/nonexistent/domains.toml".to_string(),
    };
    let result = execute_validate(&args, &cfg());
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("cannot read"));
}

// -- malformed TOML --------------------------------------------------------

#[test]
fn validate_malformed_toml_reports_error() {
    let result = validate_content("malformed", "not valid toml {{{");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("invalid registry TOML"));
}

// -- missing domains section -----------------------------------------------

#[test]
fn validate_missing_domains_section_reports_error() {
    let result = validate_content("no_domains", "[other]\nkey = \"val\"\n");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("missing or not a table"));
}

// -- broad alias -----------------------------------------------------------

#[test]
fn validate_broad_alias_reports_error_with_line() {
    let result = validate_content("broad_alias", "[domains]\n\"x.com\" = [\"code\"]\n");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("broad alias rejected"));
    // The "code" alias is on line 2 (key line), since it's in the same array
    assert!(err.contains("at line 2"));
}

// -- bare (unquoted) key ---------------------------------------------------

#[test]
fn validate_bare_key_reports_line() {
    // A dotless bare key must resolve through the line map like a quoted key.
    // (A dotted bare key like mybank.com parses as a nested table in TOML, so
    // real domains are always quoted.)
    let result = validate_content("bare_key", "[domains]\nintranet = [\"code\"]\n");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("broad alias rejected"));
    assert!(err.contains("at line 2"));
}

// -- empty array -----------------------------------------------------------

#[test]
fn validate_empty_aliases_reports_error() {
    let result = validate_content("empty_aliases", "[domains]\n\"x.com\" = []\n");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("has no aliases"));
}

// -- empty string alias ----------------------------------------------------

#[test]
fn validate_empty_string_alias_reports_error() {
    let result = validate_content("empty_string", "[domains]\n\"x.com\" = [\"\"]\n");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("alias must not be empty"));
    assert!(err.contains("at line 2"));
}

// -- multi-line array broad alias on a specific line -----------------------

#[test]
fn validate_broad_alias_multi_line_reports_line() {
    let result = validate_content(
        "broad_multiline",
        "[domains]\n\"example.com\" = [\n  \"MyBank\",\n  \"login\",\n]\n",
    );
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("broad alias rejected"));
    // The alias "login" should be reported at its own line (4)
    assert!(err.contains("at line 4"));
}

// -- non-string alias in array --------------------------------------------

#[test]
fn validate_non_string_alias_reports_error() {
    let result = validate_content("nonstring", "[domains]\n\"x.com\" = [\"Example\", 5]\n");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("alias must be a string"));
    assert!(err.contains("at line 2"));
}
