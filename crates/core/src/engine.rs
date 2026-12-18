#![forbid(unsafe_code)]

//! OTP matching engine — extraction, domain binding, freshness, dedup, fail-closed.
//! Mirrors TLA+ MergeAndMatch, Classify, FailClosed, UniqueOk.

use crate::config::Config;
use crate::error::OtpError;
use crate::extract::extract_codes;
use crate::registry::DomainRegistry;
use crate::types::{OtpRequest, RawMessage, RetrievalOutcome, Source, TimeWindow};
use std::collections::HashSet;

/// A pluggable source of raw OTP messages.
///
/// Declared in `otp-core` so `otp-readers` can implement it
/// without creating a circular dependency.  Readers must be
/// `Sync + Send` so the engine can query them concurrently.
pub trait SourceReader: Sync + Send {
    /// Read raw messages that fall within the given time window.
    fn read(&self, window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError>;
}

/// Runs the merge-and-match pipeline over messages from source readers.
///
/// Calls each reader's `read`, collects the messages, then applies
/// all six candidate rules across the merged set: keyword extraction,
/// domain binding, freshness filtering, deduplication by distinct
/// code, and fail-closed classification.  Returns exactly one code
/// on success, or a structured error reason.
pub fn retrieve(
    registry: &DomainRegistry,
    req: &OtpRequest,
    readers: &[&dyn SourceReader],
    cfg: &Config,
) -> RetrievalOutcome {
    let aliases = match registry.lookup(&req.domain) {
        Some(a) => a,
        None => return RetrievalOutcome::failure(OtpError::DomainNotConfigured),
    };

    let max_age = req.resolved_max_age(cfg.default_max_age_seconds);

    let window = TimeWindow {
        max_age_seconds: max_age,
        wait_seconds: req.wait_seconds,
    };

    let msgs = if readers.is_empty() {
        Vec::new()
    } else {
        let (collected, any_ok, last_err) = read_sources(readers, &window).into_iter().fold(
            (Vec::new(), false, None),
            |(msgs, any_ok, last_err), res| match res {
                Ok(batch) => (
                    msgs.into_iter().chain(batch).collect::<Vec<_>>(),
                    true,
                    last_err,
                ),
                Err(e) => (msgs, any_ok, Some(e)),
            },
        );

        if !any_ok {
            // One reader that failed always carries its own error; the folded
            // error only applies when several readers failed.
            let err = match (readers.len(), last_err) {
                (1, Some(e)) => e,
                _ => OtpError::MessagesDbUnavailable,
            };
            return RetrievalOutcome::failure(err);
        }
        collected
    };

    let now = current_epoch();
    let state = msgs.iter().fold(
        GatherState {
            fresh_codes: HashSet::new(),
            fresh_source: None,
            any_domain_match: false,
            any_expired: false,
        },
        |state, msg| gather_message(state, msg, aliases, now, max_age, cfg),
    );

    if !state.any_domain_match {
        return RetrievalOutcome::failure(OtpError::NoMatchingOtp);
    }

    classify(state.fresh_codes, state.fresh_source, state.any_expired)
}

struct GatherState {
    fresh_codes: HashSet<String>,
    fresh_source: Option<Source>,
    any_domain_match: bool,
    any_expired: bool,
}

fn gather_message(
    state: GatherState,
    msg: &RawMessage,
    aliases: &[String],
    now: i64,
    max_age: u64,
    cfg: &Config,
) -> GatherState {
    if !DomainRegistry::alias_matches(&msg.sender, aliases) {
        return state;
    }
    let age = now.saturating_sub(msg.received_at) as u64;
    let extracted = extract_codes(&msg.body, cfg);
    if age <= max_age {
        let source = state.fresh_source.or_else(|| {
            extracted
                .iter()
                .any(|c| !state.fresh_codes.contains(&c.code))
                .then_some(msg.source)
        });
        GatherState {
            fresh_codes: state
                .fresh_codes
                .into_iter()
                .chain(extracted.into_iter().map(|e| e.code))
                .collect(),
            fresh_source: source,
            any_domain_match: true,
            any_expired: state.any_expired,
        }
    } else {
        GatherState {
            any_expired: state.any_expired || !extracted.is_empty(),
            any_domain_match: true,
            ..state
        }
    }
}

/// Query every reader concurrently, returning one result per reader.
///
/// A panicking reader is mapped to `MessagesDbUnavailable` so one
/// panicking source degrades to the other instead of crashing the host.
fn read_sources(
    readers: &[&dyn SourceReader],
    window: &TimeWindow,
) -> Vec<Result<Vec<RawMessage>, OtpError>> {
    std::thread::scope(|s| {
        let handles: Vec<_> = readers
            .iter()
            .map(|r| s.spawn(move || r.read(window)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Err(OtpError::MessagesDbUnavailable)))
            .collect()
    })
}

fn classify(fresh: HashSet<String>, source: Option<Source>, any_expired: bool) -> RetrievalOutcome {
    let count = fresh.len();

    if count == 0 {
        let err = if any_expired {
            OtpError::OtpExpired
        } else {
            OtpError::NoMatchingOtp
        };
        return RetrievalOutcome::failure(err);
    }

    if count == 1 {
        return match fresh.into_iter().next() {
            Some(code) => RetrievalOutcome::success(code, source),
            None => RetrievalOutcome::failure(OtpError::NoMatchingOtp),
        };
    }

    RetrievalOutcome::failure(OtpError::AmbiguousOtp)
}

/// Returns the current Unix epoch second.
fn current_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::registry::DomainRegistry;
    use crate::types::{Action, OtpRequest, RawMessage, Source};

    struct StaticReader {
        msgs: Vec<RawMessage>,
    }

    impl SourceReader for StaticReader {
        fn read(&self, _window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
            Ok(self.msgs.clone())
        }
    }

    fn test_cfg() -> Config {
        Config::default()
    }

    fn test_registry(cfg: &Config) -> DomainRegistry {
        DomainRegistry::load(
            r#"[domains]
"example.com" = ["Example Inc", "example.com"]
"#,
            cfg,
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    fn test_request(max_age: u64) -> OtpRequest {
        OtpRequest {
            action: Action::GetOtp,
            domain: "example.com".into(),
            max_age_seconds: Some(max_age),
            wait_seconds: 5,
        }
    }

    fn now() -> i64 {
        current_epoch()
    }

    fn msg(source: Source, sender: &str, body: &str, age_secs: u64) -> RawMessage {
        RawMessage {
            source,
            sender: sender.into(),
            received_at: now() - age_secs as i64,
            body: body.into(),
        }
    }

    // ── unique match → ok ──

    #[test]
    fn unique_match_returns_ok() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP is 123456", 5)];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("123456"));
        assert_eq!(outcome.source, Some(Source::Sms));
        assert_eq!(outcome.message, "One matching recent code found");
        assert_eq!(outcome.error, None);
    }

    #[test]
    fn unique_match_from_email_sender() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(
            Source::Mail,
            "no-reply@example.com",
            "Verification code: 888888",
            10,
        )];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("888888"));
        assert_eq!(outcome.source, Some(Source::Mail));
        assert_eq!(outcome.error, None);
    }

    // ── no candidate → no_matching_otp ──

    #[test]
    fn no_messages_returns_no_matching_otp() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let reader = StaticReader { msgs: vec![] };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "no_matching_otp");
        assert_eq!(outcome.error, Some(OtpError::NoMatchingOtp));
        assert!(outcome.code.is_none());
    }

    #[test]
    fn sender_outside_registry_returns_no_matching_otp() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(Source::Sms, "Unknown Bank", "Your OTP is 123456", 5)];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "no_matching_otp");
        assert_eq!(outcome.error, Some(OtpError::NoMatchingOtp));
    }

    #[test]
    fn message_without_otp_keyword_returns_no_matching_otp() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(
            Source::Sms,
            "Example Inc",
            "Hello, here is 123456 for you",
            5,
        )];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "no_matching_otp");
        assert_eq!(outcome.error, Some(OtpError::NoMatchingOtp));
    }

    // ── 2+ distinct codes → ambiguous_otp ──

    #[test]
    fn two_distinct_codes_returns_ambiguous() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(
            Source::Sms,
            "Example Inc",
            "OTP: 123456 and also 654321",
            5,
        )];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "ambiguous_otp");
        assert_eq!(outcome.error, Some(OtpError::AmbiguousOtp));
    }

    #[test]
    fn two_messages_different_codes_returns_ambiguous() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![
            msg(Source::Sms, "Example Inc", "OTP: 111111", 5),
            msg(
                Source::Mail,
                "no-reply@example.com",
                "Verification code: 222222",
                5,
            ),
        ];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "ambiguous_otp");
        assert_eq!(outcome.error, Some(OtpError::AmbiguousOtp));
    }

    // ── only expired → otp_expired ──

    #[test]
    fn only_expired_returns_otp_expired() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(10);
        let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP: 123456", 30)];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "otp_expired");
        assert_eq!(outcome.error, Some(OtpError::OtpExpired));
    }

    #[test]
    fn omitted_max_age_uses_configured_default() {
        let cfg = Config {
            default_max_age_seconds: 10,
            ..test_cfg()
        };
        let reg = test_registry(&cfg);
        let req = OtpRequest {
            action: Action::GetOtp,
            domain: "example.com".into(),
            max_age_seconds: None,
            wait_seconds: 0,
        };
        // A 30 s old message is outside the configured 10 s window; a
        // regression to any larger hardcoded default would match it.
        let msgs = vec![msg(Source::Sms, "Example Inc", "Your OTP: 123456", 30)];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "otp_expired");
    }

    // ── domain not configured ──

    #[test]
    fn domain_not_in_registry_returns_domain_not_configured() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = OtpRequest {
            action: Action::GetOtp,
            domain: "unknown.com".into(),
            max_age_seconds: Some(300),
            wait_seconds: 5,
        };
        let msgs = vec![msg(Source::Sms, "Someone", "OTP: 123456", 5)];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "domain_not_configured");
        assert_eq!(outcome.error, Some(OtpError::DomainNotConfigured));
    }

    // ── deduplication: same code from multiple messages → one result ──

    #[test]
    fn duplicate_code_from_multiple_messages_returns_one() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![
            msg(Source::Sms, "Example Inc", "OTP: 123456", 2),
            msg(Source::Mail, "no-reply@example.com", "OTP: 123456", 4),
        ];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("123456"));
        assert_eq!(outcome.error, None);
    }

    // ── freshness: mixed fresh and expired, fresh wins ──

    #[test]
    fn fresh_beats_expired_when_both_present() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(10);
        let msgs = vec![
            msg(Source::Sms, "Example Inc", "OTP: 999999", 60),
            msg(Source::Mail, "no-reply@example.com", "OTP: 444444", 5),
        ];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("444444"));
        assert_eq!(outcome.error, None);
    }

    // ── subdomain alias match ──

    #[test]
    fn subdomain_sender_matches_alias() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let msgs = vec![msg(
            Source::Mail,
            "noreply@mail.example.com",
            "Security code: 777777",
            3,
        )];
        let reader = StaticReader { msgs };
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("777777"));
        assert_eq!(outcome.error, None);
    }

    // ── reader error propagation ──

    struct ErrReader(OtpError);

    impl SourceReader for ErrReader {
        fn read(&self, _window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
            Err(self.0)
        }
    }

    #[test]
    fn single_reader_error_propagates() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let reader = ErrReader(OtpError::MailUnavailable);
        let outcome = retrieve(&reg, &req, &[&reader], &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "mail_unavailable");
        assert_eq!(outcome.error, Some(OtpError::MailUnavailable));
    }

    #[test]
    fn failed_reader_degraded_when_another_succeeds() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let good = StaticReader {
            msgs: vec![msg(
                Source::Mail,
                "no-reply@example.com",
                "Verification code: 888888",
                5,
            )],
        };
        let bad = ErrReader(OtpError::MailUnavailable);
        let readers: &[&dyn SourceReader] = &[&bad, &good];
        let outcome = retrieve(&reg, &req, readers, &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("888888"));
    }

    #[test]
    fn two_error_readers_returns_messages_db_unavailable() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let r1 = ErrReader(OtpError::MailUnavailable);
        let r2 = ErrReader(OtpError::MailUnavailable);
        let readers: &[&dyn SourceReader] = &[&r1, &r2];
        let outcome = retrieve(&reg, &req, readers, &cfg);
        assert!(!outcome.ok);
        assert_eq!(outcome.message, "messages_db_unavailable");
        assert_eq!(outcome.error, Some(OtpError::MessagesDbUnavailable));
    }

    // ── panicking reader degrades like a failed one ──

    struct PanickingReader;

    impl SourceReader for PanickingReader {
        fn read(&self, _window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
            panic!("simulated source panic");
        }
    }

    #[test]
    fn panicking_reader_degrades_to_other_source() {
        let cfg = test_cfg();
        let reg = test_registry(&cfg);
        let req = test_request(300);
        let good = StaticReader {
            msgs: vec![msg(
                Source::Mail,
                "no-reply@example.com",
                "Verification code: 888888",
                5,
            )],
        };
        let bad = PanickingReader;
        let readers: &[&dyn SourceReader] = &[&bad, &good];
        let outcome = retrieve(&reg, &req, readers, &cfg);
        assert!(outcome.ok);
        assert_eq!(outcome.code.as_deref(), Some("888888"));
    }
}
