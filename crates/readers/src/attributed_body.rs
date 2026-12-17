#![forbid(unsafe_code)]

//! Typedstream-attributedBody decoder for Messages content.
//!
//! Checks the `04 <len> "streamtyped"` header magic and literal,
//! skips the version byte, then scans forward for an `NSString` or
//! `NSMutableString` class literal and
//! extracts the string payload that follows the class's `2B` instance marker.
//! The length prefix uses Apple's typedstream varint convention:
//! `00..7F` literal, `81` = uint16 LE, `82` = uint32 LE.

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

/// Scans forward from `start` for the class name, then advances past it
/// and looks for the `2B` instance marker to extract a varint-prefixed
/// UTF-8 string.
fn find_and_extract_nsstring(data: &[u8], start: usize) -> Option<String> {
    let names: &[&[u8]] = &[b"NSString", b"NSMutableString"];
    for needle in names {
        if let Some(s) = extract_from_class(data, start, needle) {
            return Some(s);
        }
    }
    None
}

/// Locates a class-name literal, then finds the next `2B` ('+') instance
/// marker and reads the payload that follows.
///
/// The `2B` search is a heuristic — it assumes the first `+` after the
/// class name is the real instance marker. Apple's stream has tag bytes
/// and other class names between the definition and the instance; a `+`
/// byte inside another object's data before the real marker would misread.
/// Harm is low: a wrong body yields no OTP.
fn extract_from_class(data: &[u8], start: usize, class_name: &[u8]) -> Option<String> {
    let name_pos = crate::mime::memmem(&data[start..], class_name)? + start;

    let scan_from = name_pos + class_name.len();
    let marker = crate::mime::memmem(&data[scan_from..], &[0x2B])? + scan_from;
    let payload_start = marker + 1;

    read_varint_string(data, payload_start)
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
    fn blob_with_suffix(suffix: &[u8]) -> Vec<u8> {
        // version 1000 LE follows the streamtyped literal
        [
            &[0x04, 0x0B][..],
            b"streamtyped",
            &[0x81, 0xE8, 0x03],
            suffix,
        ]
        .concat()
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
        let blob = [0x05, 0x0B, b's', b't'];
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
        let blob = blob_with_suffix(b"NSString\x01\x2B\x04test");
        assert_eq!(decode_attributed_body(&blob).as_deref(), Some("test"));
    }

    #[test]
    fn varint_81_uint16() {
        let text = "ab".repeat(100); // 200 chars, needs uint16
        let blob = [
            blob_with_suffix(b"NSString\x01\x2B\x81"),
            vec![(text.len() & 0xFF) as u8, ((text.len() >> 8) & 0xFF) as u8],
            text.as_bytes().to_vec(),
        ]
        .concat();
        assert_eq!(
            decode_attributed_body(&blob).as_deref(),
            Some(text.as_str())
        );
    }

    #[test]
    fn varint_82_uint32() {
        let blob = blob_with_suffix(b"NSString\x01\x2B\x82\x10\x00\x00\x00hwllo-world-1234");
        assert_eq!(
            decode_attributed_body(&blob).as_deref(),
            Some("hwllo-world-1234")
        );
    }

    #[test]
    fn bad_utf8_returns_none() {
        let blob = blob_with_suffix(b"NSString\x01\x2B\x02\xFF\xFE");
        assert_eq!(decode_attributed_body(&blob), None);
    }

    #[test]
    fn ns_mutable_string_extracted() {
        let blob = blob_with_suffix(b"NSMutableString\x01\x2B\x05hello");
        assert_eq!(decode_attributed_body(&blob).as_deref(), Some("hello"));
    }

    #[test]
    fn truncated_mid_body_returns_none() {
        // Valid header and class marker, but length claims 200 bytes
        // and stream ends after only 5.
        let blob = [
            blob_with_suffix(b"NSString\x01\x2B\x81\xC8\x00"),
            b"short".to_vec(),
        ]
        .concat();
        assert_eq!(decode_attributed_body(&blob), None);
    }

    #[test]
    fn unknown_length_prefix_returns_none() {
        // 0x80 is not a valid typedstream varint prefix.
        let blob = blob_with_suffix(b"NSString\x01\x2B\x80");
        assert_eq!(decode_attributed_body(&blob), None);
    }

    #[test]
    fn marker_missing_after_class_returns_none() {
        // Header + "NSString" but no 0x2B instance marker.
        // Ends here — no 0x2B.
        let blob = [
            &[0x04, 0x0B][..],
            b"streamtyped",
            &[0x81, 0xE8, 0x03],
            b"NSString\x01",
        ]
        .concat();
        assert_eq!(decode_attributed_body(&blob), None);
    }
}
