#![forbid(unsafe_code)]

//! Domain registry mapping hostnames to known sender/brand aliases.
// Owned by VAS-50 — stubbed here so the workspace compiles.

/// A user-editable mapping from website hostnames to sender aliases.
#[derive(Debug, Clone, Default)]
pub struct DomainRegistry {}

impl DomainRegistry {
    /// Looks up the aliases for a given domain.
    pub fn lookup(&self, _domain: &str) -> Option<&[String]> {
        None
    }
}
