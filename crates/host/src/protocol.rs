#![forbid(unsafe_code)]

//! Chrome Native Messaging protocol — length-prefixed JSON on stdio.
//! 4-byte little-endian length prefix + UTF-8 JSON payload.
//! Maximum frame size comes from `Config::max_frame_size`.

use std::io::{self, Read, Write};

use otp_core::error::OtpError;

/// Read a length-prefixed JSON frame from a reader, enforcing `max_frame_size`.
/// Returns `Ok(None)` on clean EOF (zero bytes read for the length prefix).
pub fn read_frame<R: Read>(
    reader: &mut R,
    max_frame_size: u32,
) -> Result<Option<String>, OtpError> {
    let first = read_up_to(reader.by_ref(), 1).map_err(|_| OtpError::InvalidRequest)?;
    if first.is_empty() {
        return Ok(None);
    }
    let rest = read_up_to(reader.by_ref(), 3).map_err(|_| OtpError::InvalidRequest)?;
    if rest.len() != 3 {
        return Err(OtpError::InvalidRequest);
    }
    let len_buf = [first[0], rest[0], rest[1], rest[2]];

    let len = u32::from_le_bytes(len_buf);
    if len > max_frame_size {
        return Err(OtpError::InvalidRequest);
    }

    let buf = read_up_to(reader.by_ref(), len as usize).map_err(|_| OtpError::InvalidRequest)?;
    if buf.len() != len as usize {
        return Err(OtpError::InvalidRequest);
    }

    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| OtpError::InvalidRequest)
}

/// Read at most `limit` bytes, mapping clean EOF to a shorter vector.
fn read_up_to<R: Read>(reader: R, limit: usize) -> io::Result<Vec<u8>> {
    ReaderBytes {
        inner: reader.take(limit as u64),
    }
    .collect()
}

struct ReaderBytes<R: Read> {
    inner: R,
}

impl<R: Read> Iterator for ReaderBytes<R> {
    type Item = io::Result<u8>;

    fn next(&mut self) -> Option<Self::Item> {
        read_byte(&mut self.inner).transpose()
    }
}

fn read_byte<R: Read>(reader: &mut R) -> io::Result<Option<u8>> {
    let buf = &mut [0u8; 1];
    match reader.read(buf) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(buf[0])),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => read_byte(reader),
        Err(e) => Err(e),
    }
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
