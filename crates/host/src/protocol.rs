#![forbid(unsafe_code)]

//! Chrome Native Messaging protocol — length-prefixed JSON on stdio.
//! 4-byte little-endian length prefix + UTF-8 JSON payload.
//! Maximum frame size: 1 MiB.

use std::io::{self, Read, Write};

use otp_core::error::OtpError;

/// Maximum frame size in bytes: 1 MiB.
pub const MAX_FRAME_SIZE: u32 = 1_048_576;

/// Read a length-prefixed JSON frame from a reader, enforcing `max_frame_size`.
/// Returns `Ok(None)` on clean EOF (zero bytes read for the length prefix).
pub fn read_frame<R: Read>(
    reader: &mut R,
    max_frame_size: u32,
) -> Result<Option<String>, OtpError> {
    let mut len_buf = [0u8; 4];
    let mut total = 0;
    while total < 4 {
        match reader.read(&mut len_buf[total..]) {
            Ok(0) if total == 0 => return Ok(None),
            Ok(0) => return Err(OtpError::InvalidRequest),
            Ok(n) => total += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(OtpError::InvalidRequest),
        }
    }

    let len = u32::from_le_bytes(len_buf);
    if len > max_frame_size {
        return Err(OtpError::InvalidRequest);
    }

    let mut buf = vec![0u8; len as usize];
    reader
        .read_exact(&mut buf)
        .map_err(|_| OtpError::InvalidRequest)?;

    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| OtpError::InvalidRequest)
}

/// Write a length-prefixed JSON frame to a writer, enforcing `max_frame_size`.
pub fn write_frame<W: Write>(
    writer: &mut W,
    json: &str,
    max_frame_size: u32,
) -> Result<(), OtpError> {
    let bytes = json.as_bytes();
    if bytes.len() > max_frame_size as usize {
        return Err(OtpError::InvalidRequest);
    }

    let len = bytes.len() as u32;
    writer
        .write_all(&len.to_le_bytes())
        .map_err(|_| OtpError::InvalidRequest)?;
    writer
        .write_all(bytes)
        .map_err(|_| OtpError::InvalidRequest)?;
    writer.flush().map_err(|_| OtpError::InvalidRequest)?;

    Ok(())
}

/// Read one message from stdin, using `MAX_FRAME_SIZE`.
pub fn read_message() -> Result<Option<String>, OtpError> {
    let stdin = io::stdin();
    read_frame(&mut stdin.lock(), MAX_FRAME_SIZE)
}

/// Write one message to stdout, using `MAX_FRAME_SIZE`.
pub fn write_message(json: &str) -> Result<(), OtpError> {
    let stdout = io::stdout();
    write_frame(&mut stdout.lock(), json, MAX_FRAME_SIZE)
}
