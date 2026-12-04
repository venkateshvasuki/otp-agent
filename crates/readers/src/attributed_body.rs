#![forbid(unsafe_code)]

//! Typedstream-attributedBody decoder for Messages content.
//!
//! Scans the attributedBody blob for a streamtyped header, then locates
//! the first NSString or NSMutableString and extracts its payload. The
//! parser follows the format described by published typedstream analyses:
//! `04 <len> "streamtyped" 81 <version>` header, followed by tag-encoded
//! class definitions and object instances delimited by `2B` ('+') markers.

/// Attempts to decode an attributedBody typedstream blob into plain text.
///
/// Returns `None` when the blob is malformed, truncated, contains invalid
/// UTF-8, or lacks an NSString/NSMutableString object.
pub fn decode_attributed_body(data: &[u8]) -> Option<String> {
    let pos = skip_streamtyped_header(data)?;
    find_and_extract_nsstring(data, pos)
}

/// Validates the streamtyped header and returns the byte offset of the
/// first byte after it, or `None` if the header is missing or truncated.
fn skip_streamtyped_header(data: &[u8]) -> Option<usize> {
    if data.len() < 4 {
        return None;
    }
    if data[0] != 0x04 {
        return None;
    }
    // Byte 1 is the length of the ASCII literal "streamtyped" (normally 0x0B).
    let lit_len = data[1] as usize;
    let lit_start = 2usize;
    let lit_end = lit_start.checked_add(lit_len)?;
    let lit_bytes = data.get(lit_start..lit_end)?;
    if lit_bytes != b"streamtyped" {
        return None;
    }
    lit_end.checked_add(1) // skip past the 0x81 version byte
}

/// Scans forward from `start` for the class name, then advances past the
/// class-version byte and looks for the `2B` instance marker to extract a
/// varint-prefixed UTF-8 string.
fn find_and_extract_nsstring(data: &[u8], start: usize) -> Option<String> {
    let names: &[&[u8]] = &[b"NSString", b"NSMutableString"];
    for needle in names {
        if let Some(s) = extract_from_class(data, start, needle) {
            return Some(s);
        }
    }
    None
}

/// Locates a class-name match, jumps to its `2B` instance marker, and
/// reads the string payload.
fn extract_from_class(data: &[u8], start: usize, class_name: &[u8]) -> Option<String> {
    let name_pos = find_subsequence(data, start, class_name)?;

    let scan_from = name_pos + class_name.len();
    let marker = find_subsequence(data, scan_from, &[0x2B])?;
    let payload_start = marker + 1;

    read_varint_string(data, payload_start)
}

/// Linear scan for a byte subsequence.
fn find_subsequence(data: &[u8], start: usize, pat: &[u8]) -> Option<usize> {
    if pat.is_empty() || data.len() < pat.len() {
        return None;
    }
    let end = data.len() - pat.len();
    let mut i = start;
    while i <= end {
        if data[i..].starts_with(pat) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Read a typedstream varint-encoded length followed by that many UTF-8 bytes.
///
/// Length encoding (Apple's typedstream convention):
///
/// - `00..7F`: literal (the byte itself is the length).
/// - `81`: uint16 LE (2 bytes follow).
/// - `82`: uint32 LE (4 bytes follow).
fn read_varint_string(data: &[u8], pos: usize) -> Option<String> {
    let first = *data.get(pos)?;
    let (len, after_len) = if first <= 0x7F {
        (first as usize, pos + 1)
    } else if first == 0x81 {
        let lo = *data.get(pos + 1)? as usize;
        let hi = *data.get(pos + 2)? as usize;
        (lo | (hi << 8), pos + 3)
    } else if first == 0x82 {
        let b0 = *data.get(pos + 1)? as usize;
        let b1 = *data.get(pos + 2)? as usize;
        let b2 = *data.get(pos + 3)? as usize;
        let b3 = *data.get(pos + 4)? as usize;
        (b0 | (b1 << 8) | (b2 << 16) | (b3 << 24), pos + 5)
    } else {
        return None;
    };

    let bytes = data.get(after_len..after_len.checked_add(len)?)?;
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal valid streamtyped header + class preamble for inline tests.
    fn blob_with_payload(suffix: &[u8]) -> Vec<u8> {
        let mut h = vec![0x04, 0x0B];
        h.extend_from_slice(b"streamtyped");
        h.extend_from_slice(&[0x81, 0xE8, 0x03]); // version 1000 LE
        h.extend_from_slice(suffix);
        h
    }

    // ── header ──

    #[test]
    fn empty_blob_is_none() {
        assert_eq!(decode_attributed_body(b""), None);
    }

    #[test]
    fn missing_header_returns_none() {
        assert_eq!(decode_attributed_body(b"no header here"), None);
    }

    #[test]
    fn wrong_magic_returns_none() {
        let blob = [
            0x05, 0x0B, b's', b't', b'r', b'e', b'a', b'm', b't', b'y', b'p', b'e', b'd',
        ];
        assert_eq!(decode_attributed_body(&blob), None);
    }

    #[test]
    fn streamtyped_header_wrong_literal_returns_none() {
        let blob = [
            0x04, 0x0B, b'N', b'O', b'T', b'S', b'T', b'R', b'E', b'A', b'M', b'T', b'Y',
        ];
        assert_eq!(decode_attributed_body(&blob), None);
    }

    // ── varint ──

    #[test]
    fn varint_literal_small() {
        let blob = blob_with_payload(b"NSString\x01\x2B\x04test");
        assert_eq!(decode_attributed_body(&blob).as_deref(), Some("test"));
    }

    #[test]
    fn varint_81_uint16() {
        let text = "ab".repeat(100); // 200 chars, needs uint16
        let mut blob = blob_with_payload(b"NSString\x01\x2B\x81");
        blob.push((text.len() & 0xFF) as u8);
        blob.push(((text.len() >> 8) & 0xFF) as u8);
        blob.extend_from_slice(text.as_bytes());
        assert_eq!(
            decode_attributed_body(&blob).as_deref(),
            Some(text.as_str())
        );
    }

    #[test]
    fn varint_82_uint32() {
        let blob = blob_with_payload(b"NSString\x01\x2B\x82\x10\x00\x00\x00hwllo-world-1234");
        assert_eq!(
            decode_attributed_body(&blob).as_deref(),
            Some("hwllo-world-1234")
        );
    }

    #[test]
    fn bad_utf8_returns_none() {
        let blob = blob_with_payload(b"NSString\x01\x2B\x02\xFF\xFE");
        assert_eq!(decode_attributed_body(&blob), None);
    }

    #[test]
    fn ns_mutable_string_extracted() {
        let blob = blob_with_payload(b"NSMutableString\x01\x2B\x05hello");
        assert_eq!(decode_attributed_body(&blob).as_deref(), Some("hello"));
    }
}
