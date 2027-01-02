//! Official embed playback only; no media extraction or availability claims.

use flasharr_core::domain::{error::CoreError, youtube::YouTubePlayback};

/// Accept a bare YouTube video ID, never a URL, playlist, or query string.
/// Playback availability and embedding permission remain enforced by YouTube.
pub fn playback(id: &str) -> Result<YouTubePlayback, CoreError> {
    if id.len() != 11
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(CoreError::invalid(
            "YouTube video ID must be exactly 11 ASCII letters, digits, underscores, or hyphens.",
        ));
    }

    Ok(YouTubePlayback {
        video_id: id.to_owned(),
        embed_url: format!("https://www.youtube.com/embed/{id}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_valid_id_in_official_embed() -> Result<(), CoreError> {
        for id in ["Abc012_-XYZ", "___________", "-----------", "01234567890"] {
            let output = playback(id)?;
            assert_eq!(output.video_id, id);
            assert_eq!(
                output.embed_url,
                format!("https://www.youtube.com/embed/{id}")
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_non_ids_without_normalizing() {
        for id in [
            "",
            "Abc012_-XY",
            "Abc012_-XYZZ",
            " Abc012_-XYZ",
            "Abc012_-XYZ ",
            "Abc012_-XY\n",
            "Abc012_-XY\0",
            "Abc012_-XY?",
            "Abc012_-XY/",
            "Abc012_-XY#",
            "Abc012_-XY&",
            "Abc012_-XY%",
            "Abc012_-Xé",
            "https://www.youtube.com/watch?v=Abc012_-XYZ",
            "https://youtu.be/Abc012_-XYZ",
            "Abc012_-XYZ?autoplay=1",
        ] {
            assert!(playback(id).is_err(), "accepted invalid ID: {id:?}");
        }
    }
}
