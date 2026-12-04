#![forbid(unsafe_code)]

use otp_readers::attributed_body;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("tests");
    p.push("fixtures");
    p.push("attributed");
    p.push(name);
    p
}

fn read_fixture(name: &str) -> Vec<u8> {
    #[allow(clippy::expect_used)]
    std::fs::read(fixture(name)).expect("fixture should be readable")
}

#[test]
fn decode_8bit_length_ns_mutable_string() {
    let blob = read_fixture("version_00_04_8bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("Your code is 123456"));
}

#[test]
fn decode_16bit_length_ns_string() {
    let blob = read_fixture("version_00_04_16bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("OTP: 789012"));
}

#[test]
fn decode_store_version_variant() {
    let blob = read_fixture("version_00_05_8bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("Hello world"));
}

#[test]
fn malformed_truncated_returns_none() {
    let blob = read_fixture("malformed_truncated.bin");
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}

#[test]
fn malformed_unknown_class_returns_none() {
    let blob = read_fixture("malformed_unknown_class.bin");
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}

#[test]
fn empty_blob_returns_none() {
    let blob = read_fixture("empty.bin");
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}

#[test]
fn bad_magic_returns_none() {
    let blob = [0xFF, 0x81, 0x00, 0x04, 0x01, 0x08];
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}

#[test]
fn bad_utf8_returns_none() {
    // Valid stream structure but invalid UTF-8 in string payload.
    let blob = [
        0x04, 0x81, 0x00, 0x04, // header
        0x01, 0x08, // class def, len 8
        b'N', b'S', b'S', b't', b'r', b'i', b'n', b'g', 0x00, 0x02, // class version
        0x81, 0x00, // object ref, class 0
        0x02, // 8-bit length = 2
        0xFF, 0xFE, // invalid UTF-8
    ];
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}

#[test]
fn truncated_mid_string_returns_none() {
    // Length claims 100 bytes but stream ends after 5.
    let blob = [
        0x04, 0x81, 0x00, 0x04, 0x01, 0x08, b'N', b'S', b'S', b't', b'r', b'i', b'n', b'g', 0x00,
        0x02, 0x81, 0x00, 0x64, // 8-bit length = 100
        b'h', b'e', // only 2 bytes follow
    ];
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}
