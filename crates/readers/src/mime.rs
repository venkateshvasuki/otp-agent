#![forbid(unsafe_code)]

//! MIME parsing and decoding for email bodies.
//!
//! Decodes text/plain parts with transfer encodings
//! (quoted-printable, base64), and strips text/html to text
//! when no plain part exists.

/// Extracts text/plain content from a MIME email,
/// falling back to stripped text/html.
pub fn decode_body(raw: &[u8]) -> Option<String> {
    let (headers, body) = split_headers_body(raw)?;
    let content_type = get_header(&headers, "content-type");
    let ct_lower = content_type.as_deref().map(|s| s.to_lowercase());

    if let Some(ref ct) = ct_lower {
        if ct.starts_with("multipart/") {
            if let Some(ref orig_ct) = content_type {
                if let Some(boundary) = extract_param(orig_ct, "boundary") {
                    let parts = split_multipart_parts(body, &boundary);
                    return find_best_text(&parts);
                }
            }
        }
    }

    if let Some(ref ct) = ct_lower {
        if ct.starts_with("text/") {
            let text = decode_text_part(
                &headers,
                body,
                content_type.as_deref().unwrap_or("text/plain"),
            );

            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                return None;
            }
            if ct.starts_with("text/html") {
                return Some(strip_html(&trimmed));
            }
            return Some(trimmed);
        }
    }

    // A non-text Content-Type is present; skip.
    if ct_lower.is_some() {
        return None;
    }

    // No Content-Type — treat body as plain text.
    let text = String::from_utf8_lossy(body).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Split raw message into header block and body after the
/// first blank line.
fn split_headers_body(raw: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    for i in 0..raw.len().saturating_sub(3) {
        if raw[i..i + 4] == *b"\r\n\r\n" {
            return Some((raw[..i].to_vec(), &raw[i + 4..]));
        }
    }
    for i in 0..raw.len().saturating_sub(1) {
        if raw[i] == b'\n' && raw[i + 1] == b'\n' {
            return Some((raw[..i].to_vec(), &raw[i + 2..]));
        }
    }
    None
}

fn get_header(headers: &[u8], name: &str) -> Option<String> {
    let text = String::from_utf8_lossy(headers);
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name) {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Pull a parameter value from a Content-Type field,
/// case‑insensitive name, tolerant of spaces around `=`.
fn extract_param(content_type: &str, name: &str) -> Option<String> {
    let name_lower = name.to_lowercase();
    for param in content_type.split(';').skip(1) {
        let param = param.trim();
        if let Some((k, v)) = param.split_once('=') {
            if k.trim().eq_ignore_ascii_case(&name_lower) {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

struct MimePart {
    headers: Vec<u8>,
    body: Vec<u8>,
}

/// Split a multipart body on `--boundary` and parse each
/// part into its own header block + body.
fn split_multipart_parts(body: &[u8], boundary: &str) -> Vec<MimePart> {
    let delim = format!("--{}", boundary);
    let delim_bytes = delim.as_bytes();
    let close_delim = format!("--{}--", boundary);
    let close_bytes = close_delim.as_bytes();

    let mut parts: Vec<MimePart> = Vec::new();

    let pos = match memmem(body, delim_bytes) {
        Some(p) => p,
        None => return parts,
    };
    let mut start = pos + delim_bytes.len();
    start = skip_crlf(body, start);

    while start < body.len() {
        let remaining = &body[start..];

        let next_delim = memmem(remaining, delim_bytes);
        let found_close = next_delim.is_some_and(|p| remaining[p..].starts_with(close_bytes));

        match next_delim {
            Some(p) => {
                let part_slice = strip_trailing_crlf(&remaining[..p]);
                if let Some((h, b)) = split_headers_body(part_slice) {
                    parts.push(MimePart {
                        headers: h,
                        body: b.to_vec(),
                    });
                }
                if found_close {
                    break;
                }
                start += p + delim_bytes.len();
                start = skip_crlf(body, start);
            }
            None => {
                // No more delimiters; treat remaining bytes as the last part.
                let part_slice = strip_trailing_crlf(remaining);
                if let Some((h, b)) = split_headers_body(part_slice) {
                    parts.push(MimePart {
                        headers: h,
                        body: b.to_vec(),
                    });
                }
                break;
            }
        }
    }

    parts
}

/// Decode a single text part: transfer encoding then charset.
fn decode_text_part(headers: &[u8], body: &[u8], content_type: &str) -> String {
    let encoding = get_header(headers, "content-transfer-encoding");
    let charset = extract_param(content_type, "charset");
    let decoded = decode_transfer(body, encoding.as_deref());
    bytes_to_string(&decoded, charset.as_deref())
}

/// Prefer text/plain, fall back to text/html stripped.
fn find_best_text(parts: &[MimePart]) -> Option<String> {
    let mut html_text: Option<String> = None;

    for part in parts {
        let ct = get_header(&part.headers, "content-type");
        let ct_lower = ct.as_deref().map(|s| s.to_lowercase());

        if let Some(ref ct) = ct_lower {
            if ct.starts_with("text/") {
                let text = decode_text_part(&part.headers, &part.body, ct);
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }

                if ct.starts_with("text/plain") {
                    return Some(trimmed.to_string());
                }
                if ct.starts_with("text/html") && html_text.is_none() {
                    html_text = Some(strip_html(trimmed));
                }
            }
        }
    }

    html_text
}

fn decode_transfer(body: &[u8], encoding: Option<&str>) -> Vec<u8> {
    match encoding {
        Some(e) if e.eq_ignore_ascii_case("base64") => decode_base64(body),
        Some(e) if e.eq_ignore_ascii_case("quoted-printable") => decode_quoted_printable(body),
        _ => body.to_vec(),
    }
}

fn bytes_to_string(bytes: &[u8], charset: Option<&str>) -> String {
    match charset {
        Some(cs) if cs.eq_ignore_ascii_case("iso-8859-1") || cs.eq_ignore_ascii_case("latin1") => {
            bytes.iter().map(|&b| b as char).collect()
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Standard base64 decoder (no URL-safe mapping).
/// Public so the Gmail reader can feed it url-decoded input.
pub fn decode_base64(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;

    for &b in input {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }

    out
}

fn decode_quoted_printable(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;

    while i < input.len() {
        if input[i] == b'=' {
            if i + 2 < input.len() {
                if input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                    i += 3;
                    continue;
                }
                if input[i + 1] == b'\n' {
                    i += 2;
                    continue;
                }
                let hi = input[i + 1];
                let lo = input[i + 2];
                if hi.is_ascii_hexdigit() && lo.is_ascii_hexdigit() {
                    let hex_val = |b: u8| -> u8 {
                        match b {
                            b'0'..=b'9' => b - b'0',
                            b'a'..=b'f' => b - b'a' + 10,
                            b'A'..=b'F' => b - b'A' + 10,
                            _ => 0,
                        }
                    };
                    out.push(hex_val(hi) << 4 | hex_val(lo));
                    i += 3;
                    continue;
                }
            }
            out.push(b'=');
            i += 1;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }

    out
}

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;

    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }

    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .replace("&#39;", "'");

    let lines: Vec<&str> = out
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        out.trim().to_string()
    } else {
        lines.join(" ")
    }
}

pub(crate) fn memmem(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Strip trailing CRLF or LF from a byte slice (inline, no copy).
fn strip_trailing_crlf(data: &[u8]) -> &[u8] {
    let end = data.len();
    if end >= 2 && data[end - 2] == b'\r' && data[end - 1] == b'\n' {
        &data[..end - 2]
    } else if end >= 1 && data[end - 1] == b'\n' {
        &data[..end - 1]
    } else {
        data
    }
}

fn skip_crlf(data: &[u8], pos: usize) -> usize {
    let mut p = pos;
    if p < data.len() && data[p] == b'\r' {
        p += 1;
    }
    if p < data.len() && data[p] == b'\n' {
        p += 1;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memmem_empty_needle_returns_zero() {
        assert_eq!(memmem(b"abc", b""), Some(0));
    }

    #[test]
    fn decode_7bit_plain_text() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 7bit\r\n\r\nYour code is 123456";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_no_content_type_treats_as_text() {
        let raw = b"From: sender@example.com\r\n\r\nPlain body with no headers";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Plain body with no headers"));
    }

    #[test]
    fn decode_quoted_printable_ascii() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nYour code is 123456";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_quoted_printable_soft_break() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nYour co=\r\nde is 123456";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_quoted_printable_hex_escape() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nYour =63ode is 123456";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_quoted_printable_trailing_equals_is_literal() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nCode: 123456=";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Code: 123456="));
    }

    #[test]
    fn decode_base64_plain_text() {
        // "Your code is 123456" base64: WW91ciBjb2RlIGlzIDEyMzQ1Ng==
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nWW91ciBjb2RlIGlzIDEyMzQ1Ng==";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_base64_with_whitespace() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\nWW91ciBjb2Rl\r\nIGlzIDEyMzQ1\r\nNg==";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn multipart_alternative_prefers_text_plain() {
        let raw = concat!(
            "Content-Type: multipart/alternative; boundary=\"boundary\"\r\n",
            "\r\n",
            "--boundary\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Plain body\r\n",
            "--boundary\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<html><body>HTML body</body></html>\r\n",
            "--boundary--\r\n",
        );
        let result = decode_body(raw.as_bytes());
        assert_eq!(result.as_deref(), Some("Plain body"));
    }

    #[test]
    fn multipart_alternative_falls_back_to_html() {
        let raw = concat!(
            "Content-Type: multipart/alternative; boundary=\"boundary\"\r\n",
            "\r\n",
            "--boundary\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<html><body>HTML body</body></html>\r\n",
            "--boundary--\r\n",
        );
        let result = decode_body(raw.as_bytes());
        assert_eq!(result.as_deref(), Some("HTML body"));
    }

    #[test]
    fn html_only_strips_tags_to_text() {
        let raw = b"Content-Type: text/html; charset=utf-8\r\n\r\n<html><body>Your code is <b>123456</b></body></html>";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn html_only_unwraps_entities() {
        let raw = b"Content-Type: text/html; charset=utf-8\r\n\r\n<html><body>Code &lt;123456&gt;</body></html>";
        let result = decode_body(raw);
        // &lt; → <, &gt; → >
        assert_eq!(result.as_deref(), Some("Code <123456>"));
    }

    #[test]
    fn html_only_multiline_collapses_to_space() {
        let raw = b"Content-Type: text/html; charset=utf-8\r\n\r\n<html><body>\n  Your\n  code\n  is\n  123456\n</body></html>";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn decode_latin1_charsets() {
        for charset in ["iso-8859-1", "latin1"] {
            let mut raw =
                format!("Content-Type: text/plain; charset={}\r\n\r\ncaf", charset).into_bytes();
            raw.push(0xE9);
            let result = decode_body(&raw);
            assert_eq!(result.as_deref(), Some("café"));
        }
    }

    #[test]
    fn unknown_charset_falls_back_to_utf8_lossy() {
        let raw = b"Content-Type: text/plain; charset=windows-1252\r\n\r\nYour code is 123456";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Your code is 123456"));
    }

    #[test]
    fn invalid_utf8_with_unknown_charset_uses_lossy() {
        // 0xFF is invalid UTF-8; lossy replaces it with U+FFFD
        let mut raw = b"Content-Type: text/plain; charset=windows-1252\r\n\r\n".to_vec();
        raw.push(0xFF);
        raw.extend_from_slice(b"abc");
        let result = decode_body(&raw);
        assert!(result.unwrap().contains('\u{FFFD}'));
    }

    #[test]
    fn empty_body_returns_none() {
        let raw = b"Content-Type: text/plain\r\n\r\n";
        let result = decode_body(raw);
        assert_eq!(result, None);
    }

    #[test]
    fn only_headers_no_body_returns_none() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\n";
        let result = decode_body(raw);
        assert_eq!(result, None);
    }

    #[test]
    fn case_insensitive_content_type() {
        let raw = b"Content-Type: TEXT/PLAIN; charset=utf-8\r\n\r\nWorks";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Works"));
    }

    #[test]
    fn case_insensitive_transfer_encoding() {
        let raw = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: BASE64\r\n\r\nV29ya3M=";
        // "Works" base64: V29ya3M=
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("Works"));
    }

    #[test]
    fn lf_only_header_separator() {
        let raw = b"Content-Type: text/plain; charset=utf-8\n\nLF only";
        let result = decode_body(raw);
        assert_eq!(result.as_deref(), Some("LF only"));
    }

    #[test]
    fn multipart_with_boundary_quotes() {
        let raw = concat!(
            "Content-Type: multipart/alternative; boundary=\"abc-def\"\r\n",
            "\r\n",
            "--abc-def\r\n",
            "Content-Type: text/plain\r\n",
            "\r\n",
            "plain\r\n",
            "--abc-def--\r\n",
        );
        let result = decode_body(raw.as_bytes());
        assert_eq!(result.as_deref(), Some("plain"));
    }

    #[test]
    fn multipart_boundary_case_sensitive() {
        let raw = concat!(
            "Content-Type: multipart/alternative; boundary=\"AbC\"\r\n",
            "\r\n",
            "--AbC\r\n",
            "Content-Type: text/plain\r\n",
            "\r\n",
            "plain\r\n",
            "--AbC--\r\n",
        );
        let result = decode_body(raw.as_bytes());
        assert_eq!(result.as_deref(), Some("plain"));
    }

    #[test]
    fn multipart_empty_plain_falls_back_to_html() {
        // Empty body (blank line) in the text/plain part — must fall back to html.
        let raw = concat!(
            "Content-Type: multipart/alternative; boundary=\"boundary\"\r\n",
            "\r\n",
            "--boundary\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "\r\n",
            "--boundary\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<html><body>HTML body</body></html>\r\n",
            "--boundary--\r\n",
        );
        let result = decode_body(raw.as_bytes());
        assert_eq!(result.as_deref(), Some("HTML body"));
    }
}
