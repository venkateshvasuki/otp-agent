#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.

use std::io::{Read, Write};

use crate::protocol;

/// Expected JSON response for a frame error.
pub const ERROR_RESPONSE_JSON: &str =
    r#"{"ok":false,"code":null,"source":null,"message":"invalid_request"}"#;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock());
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(reader: &mut R, writer: &mut W) {
    loop {
        match protocol::read_frame(reader) {
            Ok(Some(payload)) => {
                let echo = serde_json::json!({ "echo": payload });
                if let Err(e) = protocol::write_frame(writer, &echo.to_string()) {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                let _ = protocol::write_frame(writer, ERROR_RESPONSE_JSON);
                break;
            }
        }
    }
}
