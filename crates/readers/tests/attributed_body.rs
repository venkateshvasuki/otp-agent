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

// ── valid fixtured blobs ──

#[test]
fn decode_8bit_length() {
    let blob = read_fixture("version_00_04_8bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("Your code is 123456"));
}

#[test]
fn decode_8bit_length_2() {
    // Despite the fixture name, this blob uses an 8-bit literal length.
    let blob = read_fixture("version_00_04_16bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("OTP: 789012"));
}

#[test]
fn decode_long_16bit_length() {
    let blob = read_fixture("long_16bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    let expected = "The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog. The quick brown fox jumps over the lazy dog.";
    assert_eq!(text.as_deref(), Some(expected));
}

#[test]
fn decode_store_version_variant() {
    let blob = read_fixture("version_00_05_8bit.bin");
    let text = attributed_body::decode_attributed_body(&blob);
    assert_eq!(text.as_deref(), Some("Hello world"));
}

// ── malformed blobs ──

#[test]
fn malformed_no_nsstring_returns_none() {
    let blob = read_fixture("malformed_no_nsstring.bin");
    assert_eq!(attributed_body::decode_attributed_body(&blob), None);
}
