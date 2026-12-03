#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.

use otp_core::types::RetrievalOutcome;
use serde_json::json;

use crate::protocol;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    loop {
        match protocol::read_message() {
            Ok(Some(json)) => {
                let echo = json!({ "echo": json });
                if let Err(e) = protocol::write_message(&echo.to_string()) {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                let outcome = RetrievalOutcome {
                    ok: false,
                    code: None,
                    source: None,
                    message: e.message().to_string(),
                };
                let json = match serde_json::to_string(&outcome) {
                    Ok(s) => s,
                    Err(_) => {
                        r#"{"ok":false,"code":null,"source":null,"message":"invalid_request"}"#
                            .to_string()
                    }
                };
                let _ = protocol::write_message(&json);
                break;
            }
        }
    }
}
