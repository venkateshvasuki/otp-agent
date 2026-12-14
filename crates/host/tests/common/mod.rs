use otp_core::config::Config;

/// The frame cap the tests exercise: the committed config value.
pub fn frame_cap() -> u32 {
    Config::default().max_frame_size
}
