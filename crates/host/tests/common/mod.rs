use otp_core::config::Config;

/// The frame cap the tests exercise: the committed config value.
pub fn frame_cap() -> u32 {
    Config::default().max_frame_size
}

/// Encode one length-prefixed frame with immutable test buffers.
#[allow(clippy::expect_used)]
pub fn encode_frame(json: &str, cap: u32) -> Vec<u8> {
    let buf = &mut Vec::new();
    otp_host::protocol::write_frame(buf, json, cap).expect("frame encode");
    std::mem::take(buf)
}
