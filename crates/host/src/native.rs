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
    serve(&mut stdin.lock(), &mut stdout.lock(), &cfg);
}

/// Serve the Native Messaging protocol on generic reader/writer.
pub fn serve<R: Read, W: Write>(reader: &mut R, writer: &mut W, cfg: &Config) {
    loop {
        match protocol::read_frame(reader, cfg.max_frame_size) {
            Ok(Some(payload)) => {
                let response = serde_json::json!({
                    "echo": payload,
                    "config": {
                        "otp_keywords": cfg.otp_keywords,
                        "non_otp_types": cfg.non_otp_types,
                        "native_timeout_ms": cfg.native_timeout_ms,
                    }
                });
                if let Err(e) =
                    protocol::write_frame(writer, &response.to_string(), cfg.max_frame_size)
                {
                    eprintln!("write error: {e}");
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                let _ = protocol::write_frame(writer, ERROR_RESPONSE_JSON, cfg.max_frame_size);
                break;
            }
        }
    }
}
