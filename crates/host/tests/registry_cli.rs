#![forbid(unsafe_code)]

use otp_core::config::Config;
use otp_host::cli::{execute_validate, ValidateArgs};

fn cfg() -> Config {
    Config::default()
}

fn fixture_path() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/domains.toml").to_owned()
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
    let tmp = std::env::temp_dir().join("otp_test_malformed_registry.toml");
    std::fs::write(&tmp, "not valid toml {{{").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    assert!(result.unwrap_err().contains("invalid registry TOML"));
}

// -- missing domains section -----------------------------------------------

#[test]
fn validate_missing_domains_section_reports_error() {
    let tmp = std::env::temp_dir().join("otp_test_no_domains_registry.toml");
    std::fs::write(&tmp, "[other]\nkey = \"val\"\n").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    assert!(result.unwrap_err().contains("missing or not a table"));
}

// -- broad alias -----------------------------------------------------------

#[test]
fn validate_broad_alias_reports_error_with_line() {
    let tmp = std::env::temp_dir().join("otp_test_broad_alias_registry.toml");
    std::fs::write(&tmp, "[domains]\n\"x.com\" = [\"code\"]\n").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("broad alias rejected"));
    // The "code" alias is on line 2 (key line), since it's in the same array
    assert!(err.contains("at line 2"));
}

// -- empty array -----------------------------------------------------------

#[test]
fn validate_empty_aliases_reports_error() {
    let tmp = std::env::temp_dir().join("otp_test_empty_aliases_registry.toml");
    std::fs::write(&tmp, "[domains]\n\"x.com\" = []\n").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    assert!(result.unwrap_err().contains("has no aliases"));
}

// -- empty string alias ----------------------------------------------------

#[test]
fn validate_empty_string_alias_reports_error() {
    let tmp = std::env::temp_dir().join("otp_test_empty_string_registry.toml");
    std::fs::write(&tmp, "[domains]\n\"x.com\" = [\"\"]\n").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("alias must not be empty"));
    assert!(err.contains("at line 2"));
}

// -- multi-line array broad alias on a specific line -----------------------

#[test]
fn validate_broad_alias_multi_line_reports_line() {
    let tmp = std::env::temp_dir().join("otp_test_broad_multiline_registry.toml");
    std::fs::write(
        &tmp,
        "[domains]\n\"example.com\" = [\n  \"MyBank\",\n  \"login\",\n]\n",
    )
    .unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("broad alias rejected"));
    // The alias "login" should be reported at its own line (4)
    assert!(err.contains("at line 4"));
}

// -- non-string alias in array --------------------------------------------

#[test]
fn validate_non_string_alias_reports_error() {
    let tmp = std::env::temp_dir().join("otp_test_nonstring_registry.toml");
    std::fs::write(&tmp, "[domains]\n\"x.com\" = [\"Example\", 5]\n").unwrap();

    let args = ValidateArgs {
        path: tmp.to_string_lossy().to_string(),
    };
    let result = execute_validate(&args, &cfg());
    let _ = std::fs::remove_file(&tmp);

    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.contains("alias must be a string"));
    assert!(err.contains("at line 2"));
}
