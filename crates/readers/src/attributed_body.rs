#![forbid(unsafe_code)]

//! Typedstream-attributedBody decoder for Messages content.
//! Walks the typedstream, extracts the first NSString or NSMutableString payload.

/// Attempts to decode an attributedBody typedstream blob into plain text.
///
/// Returns `None` when the blob is malformed, truncated, contains invalid
/// UTF-8, or lacks an NSString/NSMutableString object.
pub fn decode_attributed_body(data: &[u8]) -> Option<String> {
    let mut p = Parser::new(data);
    p.decode()
}

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    /// Class names in definition order. Index matches typedstream class ref.
    class_names: Vec<&'a str>,
}

impl<'a> Parser<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            class_names: Vec::new(),
        }
    }

    fn decode(&mut self) -> Option<String> {
        // Header: 04 (magic), stream-type (81 typed / 82 untyped), version LE
        if self.data.len() < 4 {
            return None;
        }
        if self.data[0] != 0x04 {
            return None;
        }
        if self.data[1] != 0x81 && self.data[1] != 0x82 {
            return None;
        }
        self.pos = 4;

        while self.pos < self.data.len() {
            let token = self.data[self.pos];
            match token {
                0x01 => self.parse_class_def()?,
                0x81 => {
                    if let Some(s) = self.parse_object_ref()? {
                        return Some(s);
                    }
                }
                _ => {
                    // Unknown token — skip defensively so we don't panic on
                    // unexpected stream content.
                    self.pos += 1;
                }
            }
        }
        None
    }

    /// Parse a class definition: 01, name-len, name-bytes, 2-byte version.
    fn parse_class_def(&mut self) -> Option<()> {
        self.pos += 1; // skip 0x01
        let name_len = *self.data.get(self.pos)? as usize;
        self.pos += 1;
        let end = self.pos.checked_add(name_len)?;
        let name_bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        let name = std::str::from_utf8(name_bytes).ok()?;
        // Skip the 2-byte class version.
        self.pos = self.pos.checked_add(2)?;
        self.class_names.push(name);
        Some(())
    }

    /// Parse an object reference: 81, class-idx-byte, then payload.
    ///
    /// Returns `Some(Some(s))` when the object is an NSString/NSMutableString
    /// whose content was decoded. Returns `Some(None)` for other class types
    /// — their payload is depth-first typedstream tokens that the outer
    /// loop continues parsing naturally.
    fn parse_object_ref(&mut self) -> Option<Option<String>> {
        self.pos += 1; // skip 0x81
        let class_idx = *self.data.get(self.pos)? as usize;
        self.pos += 1;
        let class_name = self.class_names.get(class_idx).copied()?;

        match class_name {
            "NSString" | "NSMutableString" => {
                let s = self.read_string()?;
                Some(Some(s))
            }
            _ => {
                // Container / non-string: depth-first encoding means the
                // next stream position is the beginning of the nested
                // tokens that the outer loop will process.
                Some(None)
            }
        }
    }

    /// Read a length-prefixed UTF-8 string from the current position.
    fn read_string(&mut self) -> Option<String> {
        let len = self.read_varint_length()?;
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        String::from_utf8(bytes.to_vec()).ok()
    }

    /// Decode a typedstream variable-length integer used as string length.
    ///
    /// - byte < 0x80: 8-bit length.
    /// - byte == 0x80: 16-bit length (2 little-endian bytes follow).
    /// - byte == 0x81: 32-bit length (4 little-endian bytes follow).
    fn read_varint_length(&mut self) -> Option<usize> {
        let first = *self.data.get(self.pos)?;
        self.pos += 1;
        if first < 0x80 {
            Some(first as usize)
        } else if first == 0x80 {
            let lo = *self.data.get(self.pos)? as usize;
            let hi = *self.data.get(self.pos.checked_add(1)?)? as usize;
            self.pos += 2;
            Some(lo | (hi << 8))
        } else if first == 0x81 {
            let b0 = *self.data.get(self.pos)? as usize;
            let b1 = *self.data.get(self.pos.checked_add(1)?)? as usize;
            let b2 = *self.data.get(self.pos.checked_add(2)?)? as usize;
            let b3 = *self.data.get(self.pos.checked_add(3)?)? as usize;
            self.pos += 4;
            Some(b0 | (b1 << 8) | (b2 << 16) | (b3 << 24))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_blob_is_none() {
        assert_eq!(decode_attributed_body(b""), None);
    }

    #[test]
    fn too_short_header_is_none() {
        assert_eq!(decode_attributed_body(&[0x04, 0x81]), None);
    }

    #[test]
    fn bad_magic_is_none() {
        assert_eq!(decode_attributed_body(&[0xFF, 0x81, 0x00, 0x04]), None);
    }

    #[test]
    fn irrelevant_stream_type_is_ok() {
        // 0x82 (untyped) is accepted alongside 0x81 (typed).
        let blob = &[
            0x04, 0x82, 0x00, 0x04, // header
            0x01, 0x08, // class def, len 8
            b'N', b'S', b'S', b't', b'r', b'i', b'n', b'g', 0x00, 0x02, // class version 2
            0x81, 0x00, // object ref, class 0
            0x04, // 8-bit length = 4
            b't', b'e', b's', b't',
        ];
        assert_eq!(decode_attributed_body(blob).as_deref(), Some("test"));
    }
}
