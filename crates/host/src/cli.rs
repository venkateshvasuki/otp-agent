#![forbid(unsafe_code)]

//! CLI argument parsing for the otp-host binary.
// Owned by VAS-52 — stubbed here so the workspace compiles.

/// Parsed CLI arguments.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CliArgs {
    pub domain: String,
    pub max_age_seconds: u64,
}

/// Parse CLI arguments from the given args iterator.
pub fn parse<I: IntoIterator<Item = String>>(_args: I) -> CliArgs {
    CliArgs {
        domain: String::new(),
        max_age_seconds: 180,
    }
}
