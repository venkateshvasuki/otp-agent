#![forbid(unsafe_code)]

//! Native Messaging host entry point — the stdio loop.

use std::io::{Read, Write};

use otp_core::config::Config;

use crate::protocol;

/// Expected JSON response for a frame error.
pub const ERROR_RESPONSE_JSON: &str =
    r#"{"ok":false,"code":null,"source":null,"message":"invalid_request"}"#;

/// Runs the Native Messaging stdio loop (blocking).
pub fn run_native_loop() {
    // A malformed config must not fail silently: report it, then run on defaults.
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}; using built-in defaults");
            Config::default()
        }
    };
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve(&mut stdin.lock(), &mut stdout.lock(), cfg.max_frame_size);
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(reader: &mut R, writer: &mut W, max_frame_size: u32) {
    loop {
        match protocol::read_frame(reader, max_frame_size) {
            Ok(Some(payload)) => {
                let echo = serde_json::json!({ "echo": payload });
                if let Err(e) = protocol::write_frame(writer, &echo.to_string(), max_frame_size) {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                let _ = protocol::write_frame(writer, ERROR_RESPONSE_JSON, max_frame_size);
                break;
            }
        }
    }
}
