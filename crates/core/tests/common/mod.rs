use otp_core::engine::SourceReader;
use otp_core::error::OtpError;
use otp_core::types::{RawMessage, TimeWindow};

/// A `SourceReader` that returns pre-built messages for tests.
pub struct StaticReader {
    pub msgs: Vec<RawMessage>,
}

impl SourceReader for StaticReader {
    fn read(&self, _window: &TimeWindow) -> Result<Vec<RawMessage>, OtpError> {
        Ok(self.msgs.clone())
    }
}
