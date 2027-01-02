//! Captions download requires OAuth authorization plus permission to edit the video.
//! An API key alone cannot authorize captions.list/download. Never scrape timedtext.
//! https://developers.google.com/youtube/v3/docs/captions/download
use flasharr_core::domain::CoreError;

pub fn unavailable() -> CoreError {
    CoreError::unavailable(
        "YouTube transcripts require owner-authorized OAuth captions access; API-key mode does not support transcripts",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    #[test]
    fn api_key_does_not_authorize_captions() {
        assert_eq!(unavailable().class(), &ErrorClass::Unavailable);
    }
}
