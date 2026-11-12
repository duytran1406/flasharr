//! Checks that a finished file is what it claims to be.
//!
//! File hosts sometimes answer an expired or blocked link with HTTP 200 and an
//! HTML or JSON error page. The legacy check accepted any file starting with the
//! byte `G` as MPEG-TS (bug B-IMP-11). Here a file named like a video must start
//! with a known container signature, and any file that looks like an HTML or
//! JSON document is rejected.

/// Bytes read from the start of a finished file for the check.
pub const SNIFF_LEN: usize = 1024;

const VIDEO_EXTENSIONS: [&str; 12] = [
    "mkv", "mp4", "m4v", "avi", "ts", "m2ts", "mts", "mov", "wmv", "webm", "mpg", "mpeg",
];

/// `Err(reason)` when the start of the file shows it is not what its name says.
pub fn check(file_name: &str, head: &[u8]) -> Result<(), String> {
    if looks_like_document(head) {
        return Err(format!(
            "\"{file_name}\" is a text page, not the file: the host probably sent an error page."
        ));
    }
    if is_video_name(file_name) && !has_video_signature(head) {
        return Err(format!(
            "\"{file_name}\" does not start like a video file; the download is not usable."
        ));
    }
    Ok(())
}

fn is_video_name(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .is_some_and(|ext| VIDEO_EXTENSIONS.contains(&ext.as_str()))
}

/// HTML, XML or JSON at the start, after optional whitespace and a UTF-8 BOM.
fn looks_like_document(head: &[u8]) -> bool {
    let trimmed = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let start = trimmed
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(trimmed.len());
    let rest = &trimmed[start..];
    let lower: Vec<u8> = rest.iter().take(16).map(u8::to_ascii_lowercase).collect();
    lower.starts_with(b"<!doctype")
        || lower.starts_with(b"<html")
        || lower.starts_with(b"<?xml")
        || lower.starts_with(b"<head")
        || lower.starts_with(b"<body")
        || (matches!(rest.first(), Some(b'{' | b'[')) && mostly_text(rest))
}

fn mostly_text(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(256)];
    let text = sample
        .iter()
        .filter(|byte| byte.is_ascii_graphic() || byte.is_ascii_whitespace())
        .count();
    text * 10 >= sample.len() * 9
}

fn has_video_signature(head: &[u8]) -> bool {
    is_matroska(head)
        || is_iso_media(head)
        || is_avi(head)
        || is_mpeg_ts(head)
        || is_mpeg_ps(head)
        || is_asf(head)
}

/// Matroska and WebM: EBML header.
fn is_matroska(head: &[u8]) -> bool {
    head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

/// MP4, M4V and MOV: an ISO box type at offset 4.
fn is_iso_media(head: &[u8]) -> bool {
    matches!(
        head.get(4..8),
        Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip")
    )
}

fn is_avi(head: &[u8]) -> bool {
    head.starts_with(b"RIFF") && head.get(8..12) == Some(b"AVI ")
}

/// MPEG-TS (188-byte packets) or M2TS (192-byte packets with a 4-byte prefix):
/// the sync byte `0x47` must repeat at the packet size, not just appear once.
fn is_mpeg_ts(head: &[u8]) -> bool {
    let repeats = |offset: usize, size: usize| {
        (0..4).all(|packet| head.get(offset + packet * size) == Some(&0x47))
    };
    repeats(0, 188) || repeats(4, 192)
}

/// MPEG program stream (`.mpg`): pack header start code.
fn is_mpeg_ps(head: &[u8]) -> bool {
    head.starts_with(&[0x00, 0x00, 0x01, 0xBA])
}

/// ASF (`.wmv`).
fn is_asf(head: &[u8]) -> bool {
    head.starts_with(&[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(packet: usize, prefix: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; packet * 5];
        for index in 0..5 {
            bytes[index * packet + prefix] = 0x47;
        }
        bytes
    }

    #[test]
    fn real_containers_are_accepted() {
        let mut mp4 = vec![0, 0, 0, 0x20];
        mp4.extend_from_slice(b"ftypisom");
        let mut avi = b"RIFF\x00\x00\x00\x00AVI LIST".to_vec();
        avi.resize(64, 0);
        let mkv = [0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81];
        for (name, head) in [
            ("a.mkv", mkv.to_vec()),
            ("a.mp4", mp4),
            ("a.avi", avi),
            ("a.ts", ts(188, 0)),
            ("a.m2ts", ts(192, 4)),
        ] {
            assert_eq!(check(name, &head), Ok(()), "{name}");
        }
    }

    #[test]
    fn a_text_file_starting_with_g_is_not_mpeg_ts() {
        let head = b"Good morning, this is a text file pretending to be a video.";
        assert!(check("a.ts", head).is_err());
    }

    #[test]
    fn html_and_json_error_pages_are_rejected_whatever_the_name() {
        for head in [
            &b"<!DOCTYPE html><html><body>Link expired</body></html>"[..],
            b"  <html><head><title>Error</title>",
            b"{\"code\": 404, \"msg\": \"file not found\"}",
        ] {
            assert!(check("a.mkv", head).is_err());
            assert!(check("a.zip", head).is_err());
        }
    }

    #[test]
    fn other_files_are_not_judged_by_video_signatures() {
        assert_eq!(
            check("subs.srt", b"1\n00:00:01,000 --> 00:00:02,000\nHi\n"),
            Ok(())
        );
        assert_eq!(check("archive.rar", b"Rar!\x1a\x07\x01\x00"), Ok(()));
    }
}
