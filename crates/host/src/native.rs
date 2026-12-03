#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.

use crate::protocol;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    loop {
        match protocol::read_message() {
            Ok(Some(json)) => {
                if let Err(e) = protocol::write_message(&format!("{{\"echo\":{}}}", json)) {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                let msg = serde_json::json!({
                    "ok": false,
                    "code": null,
                    "source": null,
                    "message": e.message(),
                });
                let _ = protocol::write_message(&msg.to_string());
                break;
            }
        }
    }
}
