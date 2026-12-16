//! Pure-Rust in-memory subtitle payload extractor supporting raw `.srt`/`.ass`/`.vtt`
//! text, gzipped `.gz` streams, and `.zip` archives with a bounded `10 MiB`
//! decompression guard and `SxxExx` episode selection.

use std::io::{Cursor, Read};

use flasharr_core::domain::CoreError;
use zip::ZipArchive;

use super::models::{EpisodeTag, SubtitlePayload, MAX_SUBTITLE_BYTES};

/// Maximum number of entries inspected inside a subtitle `.zip` archive.
const MAX_ZIP_ENTRIES: usize = 512;

/// Extracts and validates a `.srt`, `.ass`, or `.vtt` subtitle from raw bytes,
/// `.gz` bytes, or a `.zip` archive within [`MAX_SUBTITLE_BYTES`] (`10 MiB`).
pub fn extract_subtitle(
    raw: &[u8],
    target_episode: Option<EpisodeTag>,
) -> Result<SubtitlePayload, CoreError> {
    extract_subtitle_with_limit(raw, target_episode, MAX_SUBTITLE_BYTES)
}

/// Extracts and validates a subtitle payload with an explicit byte limit.
pub fn extract_subtitle_with_limit(
    raw: &[u8],
    target_episode: Option<EpisodeTag>,
    max_bytes: u64,
) -> Result<SubtitlePayload, CoreError> {
    if raw.is_empty() {
        return Err(CoreError::invalid("subtitle payload is empty"));
    }
    if raw.len() as u64 > max_bytes {
        return Err(CoreError::invalid(
            "subtitle payload exceeds maximum size limit",
        ));
    }
    if is_zip_magic(raw) {
        return extract_from_zip(raw, target_episode, max_bytes);
    }
    if is_gzip_magic(raw) {
        let inflated = decompress_gzip_bounded(raw, max_bytes)?;
        if is_zip_magic(&inflated) {
            return extract_from_zip(&inflated, target_episode, max_bytes);
        }
        return parse_text_subtitle(&inflated, None, max_bytes);
    }
    parse_text_subtitle(raw, None, max_bytes)
}

fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

fn is_gzip_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 18 && bytes[0] == 0x1f && bytes[1] == 0x8b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EpisodeMatch {
    Mismatched = 0,
    Untagged = 1,
    Exact = 2,
}

fn extract_from_zip(
    zip_bytes: &[u8],
    target_episode: Option<EpisodeTag>,
    max_bytes: u64,
) -> Result<SubtitlePayload, CoreError> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|_| CoreError::invalid("corrupt or unreadable subtitle ZIP archive"))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(CoreError::invalid(
            "subtitle ZIP archive contains too many entries",
        ));
    }
    let mut cumulative_bytes: u64 = 0;
    let mut best: Option<((EpisodeMatch, usize), SubtitlePayload)> = None;
    let mut saw_mismatched_episode = false;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|_| CoreError::invalid("corrupt entry in subtitle ZIP archive"))?;
        let name = entry.name().to_owned();
        if entry.is_dir() || !is_candidate_zip_entry(&name) {
            continue;
        }
        if entry.size() > max_bytes {
            return Err(CoreError::invalid(
                "subtitle ZIP entry exceeds maximum decompression limit",
            ));
        }
        let remaining = max_bytes.saturating_sub(cumulative_bytes);
        let bytes = read_bounded(&mut entry, remaining)?;
        cumulative_bytes = cumulative_bytes.saturating_add(bytes.len() as u64);

        let ep_match = match target_episode {
            Some(tag) => match classify_filename_episode(&name, tag) {
                EpisodeMatch::Mismatched => {
                    saw_mismatched_episode = true;
                    continue;
                }
                other => other,
            },
            None => EpisodeMatch::Untagged,
        };
        let Ok(payload) = parse_text_subtitle(&bytes, Some(&name), max_bytes) else {
            continue;
        };
        let rank = (ep_match, payload.bytes.len());
        if best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, payload));
        }
    }

    match best {
        Some((_, payload)) => Ok(payload),
        None if saw_mismatched_episode => Err(CoreError::not_found(
            "subtitle ZIP archive contained no file matching target episode",
        )),
        None => Err(CoreError::invalid(
            "subtitle ZIP archive contained no valid SRT, ASS, or VTT file",
        )),
    }
}

fn is_candidate_zip_entry(raw_name: &str) -> bool {
    let normalized = raw_name.replace('\\', "/");
    if normalized.starts_with("__MACOSX/") || normalized.contains("/__MACOSX/") {
        return false;
    }
    let base = normalized.rsplit('/').next().unwrap_or(&normalized);
    if base.is_empty() || base.starts_with("._") {
        return false;
    }
    let lower = base.to_ascii_lowercase();
    lower.ends_with(".srt")
        || lower.ends_with(".ass")
        || lower.ends_with(".ssa")
        || lower.ends_with(".vtt")
}

fn read_bounded<R: Read>(reader: &mut R, max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    let limit = max_bytes.saturating_add(1);
    let mut buf = Vec::new();
    reader
        .take(limit)
        .read_to_end(&mut buf)
        .map_err(|_| CoreError::invalid("failed to decompress subtitle stream"))?;
    if buf.len() as u64 > max_bytes {
        return Err(CoreError::invalid(
            "subtitle archive exceeds maximum decompression limit",
        ));
    }
    Ok(buf)
}

/// Parses an RFC 1952 `.gz` member and inflates its raw DEFLATE stream via
/// `zip` with CRC32 verification and a strict byte limit.
fn decompress_gzip_bounded(gz: &[u8], max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    let (deflate_slice, crc32, isize_hint) = parse_gzip_member(gz)?;
    if u64::from(isize_hint) > max_bytes {
        return Err(CoreError::invalid(
            "gzipped subtitle exceeds maximum decompression limit",
        ));
    }
    let synthetic_zip = wrap_deflate_in_zip(deflate_slice, crc32, isize_hint)?;
    let mut archive = ZipArchive::new(Cursor::new(synthetic_zip))
        .map_err(|_| CoreError::invalid("corrupt gzip subtitle stream"))?;
    let mut entry = archive
        .by_index(0)
        .map_err(|_| CoreError::invalid("corrupt gzip subtitle payload"))?;
    read_bounded(&mut entry, max_bytes)
}

fn parse_gzip_member(gz: &[u8]) -> Result<(&[u8], u32, u32), CoreError> {
    if gz.len() < 18 || gz[0] != 0x1f || gz[1] != 0x8b {
        return Err(CoreError::invalid("invalid gzip magic header"));
    }
    if gz[2] != 8 {
        return Err(CoreError::invalid("unsupported gzip compression method"));
    }
    let flg = gz[3];
    if flg & 0xe0 != 0 {
        return Err(CoreError::invalid("invalid gzip header flags"));
    }
    let mut pos: usize = 10;
    let body_end = gz.len() - 8;
    if flg & 0x04 != 0 {
        if pos + 2 > body_end {
            return Err(CoreError::invalid("truncated gzip extra field"));
        }
        let xlen = usize::from(u16::from_le_bytes([gz[pos], gz[pos + 1]]));
        pos = pos.saturating_add(2).saturating_add(xlen);
    }
    for mask in [0x08_u8, 0x10_u8] {
        if flg & mask != 0 {
            let rel_zero = gz
                .get(pos..body_end)
                .and_then(|slice| slice.iter().position(|&b| b == 0))
                .ok_or_else(|| CoreError::invalid("unterminated gzip header string"))?;
            pos = pos.saturating_add(rel_zero).saturating_add(1);
        }
    }
    if flg & 0x02 != 0 {
        pos = pos.saturating_add(2);
    }
    if pos > body_end {
        return Err(CoreError::invalid("truncated gzip header"));
    }
    let t = &gz[body_end..];
    let crc32 = u32::from_le_bytes([t[0], t[1], t[2], t[3]]);
    let isize_hint = u32::from_le_bytes([t[4], t[5], t[6], t[7]]);
    Ok((&gz[pos..body_end], crc32, isize_hint))
}

fn wrap_deflate_in_zip(
    deflate_data: &[u8],
    crc32: u32,
    uncompressed_hint: u32,
) -> Result<Vec<u8>, CoreError> {
    let comp_len = u32::try_from(deflate_data.len())
        .map_err(|_| CoreError::invalid("gzip stream too large"))?;
    let name = b"s.srt";
    let name_len = 5_u16;
    let mut out = Vec::with_capacity(30 + 5 + deflate_data.len() + 46 + 5 + 22);
    // Local file header (30 bytes + name)
    out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&8_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&crc32.to_le_bytes());
    out.extend_from_slice(&comp_len.to_le_bytes());
    out.extend_from_slice(&uncompressed_hint.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(deflate_data);
    let cd_offset =
        u32::try_from(out.len()).map_err(|_| CoreError::invalid("gzip wrapper offset overflow"))?;
    // Central directory header (46 bytes + name)
    out.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&20_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&8_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&crc32.to_le_bytes());
    out.extend_from_slice(&comp_len.to_le_bytes());
    out.extend_from_slice(&uncompressed_hint.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&[0_u8; 14]);
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(name);
    let cd_size = 51_u32;
    // End of central directory (22 bytes)
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&[0_u8; 4]);
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    Ok(out)
}

fn parse_text_subtitle(
    raw: &[u8],
    filename_hint: Option<&str>,
    max_bytes: u64,
) -> Result<SubtitlePayload, CoreError> {
    let utf8_bytes = normalize_text_encoding(raw, max_bytes)?;
    if utf8_bytes.is_empty() || utf8_bytes.contains(&0) {
        return Err(CoreError::invalid(
            "subtitle payload contains binary NUL bytes",
        ));
    }
    let text = String::from_utf8_lossy(&utf8_bytes);
    if looks_like_html_or_binary(&text) {
        return Err(CoreError::invalid(
            "subtitle payload is an HTML page or non-subtitle document",
        ));
    }
    let format = detect_subtitle_format(&text, filename_hint)
        .ok_or_else(|| CoreError::invalid("payload is not a valid SRT, ASS, or VTT subtitle"))?;
    Ok(SubtitlePayload {
        format: format.to_owned(),
        bytes: text.as_bytes().to_vec(),
    })
}

fn normalize_text_encoding(raw: &[u8], max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    if let Some(stripped) = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Ok(stripped.to_vec());
    }
    if let Some(le_body) = raw.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(le_body, true, max_bytes);
    }
    if let Some(be_body) = raw.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(be_body, false, max_bytes);
    }
    Ok(raw.to_vec())
}

fn decode_utf16(body: &[u8], little_endian: bool, max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    let units = body.as_chunks::<2>().0.iter().map(|pair| {
        if little_endian {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        }
    });
    let mut out = String::new();
    for ch in char::decode_utf16(units) {
        let ch = ch.map_err(|_| CoreError::invalid("invalid UTF-16 subtitle encoding"))?;
        if (out.len() + ch.len_utf8()) as u64 > max_bytes {
            return Err(CoreError::invalid(
                "decoded UTF-16 subtitle exceeds maximum size limit",
            ));
        }
        out.push(ch);
    }
    Ok(out.into_bytes())
}

fn looks_like_html_or_binary(text: &str) -> bool {
    let head: String = text.trim_start().chars().take(256).collect();
    let lower = head.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
        || lower.starts_with("<?xml")
        || lower.starts_with("mz")
        || lower.starts_with("\u{7f}elf")
        || lower.starts_with("rar!")
}

fn detect_subtitle_format(text: &str, filename_hint: Option<&str>) -> Option<&'static str> {
    let trimmed = text.trim_start();
    if trimmed.starts_with("WEBVTT") && has_timing_arrow_line(trimmed) {
        return Some("vtt");
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_ass_header = lower.contains("[script info]")
        || lower.contains("[v4+ styles]")
        || lower.contains("[v4 styles]");
    let has_ass_events = lower.contains("[events]") || lower.contains("dialogue:");
    if has_ass_header && has_ass_events {
        return Some("ass");
    }
    if has_timing_arrow_line(trimmed) {
        if let Some(hint) = filename_hint {
            if hint.to_ascii_lowercase().ends_with(".vtt") {
                return Some("vtt");
            }
        }
        return Some("srt");
    }
    None
}

fn has_timing_arrow_line(text: &str) -> bool {
    text.lines().any(|line| {
        let Some((left, right)) = line.split_once("-->") else {
            return false;
        };
        looks_like_timestamp(left.trim()) && looks_like_timestamp(right.trim())
    })
}

fn looks_like_timestamp(segment: &str) -> bool {
    let token = segment.split_whitespace().next().unwrap_or("");
    let colon_count = token.chars().filter(|&ch| ch == ':').count();
    let digit_count = token.chars().filter(char::is_ascii_digit).count();
    colon_count >= 1 && digit_count >= 4
}

fn classify_filename_episode(filename: &str, target: EpisodeTag) -> EpisodeMatch {
    let tags = extract_episode_tags(filename);
    if tags.is_empty() {
        EpisodeMatch::Untagged
    } else if tags.contains(&target) {
        EpisodeMatch::Exact
    } else {
        EpisodeMatch::Mismatched
    }
}

/// Extracts `S01E02` (including multi-episode `S01E02E03`) and `1x02` tags from a filename.
fn extract_episode_tags(filename: &str) -> Vec<EpisodeTag> {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let bytes = base.as_bytes();
    let mut tags = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if (bytes[i] == b'S' || bytes[i] == b's') && !prev_is_alnum(bytes, i) {
            if let Some((season, mut cursor)) = parse_digits_at(bytes, i + 1) {
                while cursor < bytes.len() {
                    if bytes[cursor] == b'.' || bytes[cursor] == b'-' || bytes[cursor] == b'_' {
                        cursor += 1;
                    }
                    if cursor < bytes.len() && (bytes[cursor] == b'E' || bytes[cursor] == b'e') {
                        if let Some((episode, next)) = parse_digits_at(bytes, cursor + 1) {
                            if season <= 99 && (1..=500).contains(&episode) {
                                tags.push(EpisodeTag { season, episode });
                            }
                            cursor = next;
                            continue;
                        }
                    }
                    break;
                }
                i = cursor;
                continue;
            }
        } else if bytes[i].is_ascii_digit() && !prev_is_alnum(bytes, i) {
            if let Some((season, x_pos)) = parse_digits_at(bytes, i) {
                if x_pos < bytes.len() && (bytes[x_pos] == b'x' || bytes[x_pos] == b'X') {
                    if let Some((episode, end_pos)) = parse_digits_at(bytes, x_pos + 1) {
                        if !next_is_alnum(bytes, end_pos)
                            && (1..=99).contains(&season)
                            && (1..=300).contains(&episode)
                            && !is_resolution_pair(season, episode)
                        {
                            tags.push(EpisodeTag { season, episode });
                        }
                        i = end_pos;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    tags
}

fn prev_is_alnum(bytes: &[u8], idx: usize) -> bool {
    idx > 0 && bytes[idx - 1].is_ascii_alphanumeric()
}

fn next_is_alnum(bytes: &[u8], idx: usize) -> bool {
    idx < bytes.len() && bytes[idx].is_ascii_alphanumeric()
}

fn is_resolution_pair(a: u32, b: u32) -> bool {
    matches!(
        (a, b),
        (640, _) | (720, _) | (1280, _) | (1920, _) | (3840, _) | (_, 480) | (_, 576) | (_, 720)
    )
}

fn parse_digits_at(bytes: &[u8], start: usize) -> Option<(u32, usize)> {
    let mut pos = start;
    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
    }
    if pos == start || pos - start > 4 {
        return None;
    }
    let text = std::str::from_utf8(&bytes[start..pos]).ok()?;
    let val: u32 = text.parse().ok()?;
    Some((val, pos))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const SAMPLE_VI_SRT: &str = "1\n00:00:01,000 --> 00:00:04,500\nXin chào thế giới! Đây là phụ đề Tiếng Việt.\n\n2\n00:00:05,000 --> 00:00:08,000\nChúc bạn xem phim vui vẻ.\n";
    const SAMPLE_EN_ASS: &str = "[Script Info]\nTitle: English Sub\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\n\n[Events]\nDialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,Hello world!\n";
    const SAMPLE_VTT: &str = "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nWelcome to Flasharr.\n";

    pub(crate) fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, content) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(content).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn build_gzip_from_zip_deflate(content: &[u8], fname: Option<&str>) -> Vec<u8> {
        // Compress via zip's deflate writer, then extract raw deflate + crc32 to build RFC 1952 .gz
        let zip_bytes = build_zip(&[("payload.srt", content)]);
        let crc32 = u32::from_le_bytes(zip_bytes[14..18].try_into().unwrap());
        let comp_size = u32::from_le_bytes(zip_bytes[18..22].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(zip_bytes[26..28].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(zip_bytes[28..30].try_into().unwrap()) as usize;
        let data_start = 30 + name_len + extra_len;
        let raw_deflate = &zip_bytes[data_start..data_start + comp_size];

        let mut gz = vec![0x1f, 0x8b, 0x08, if fname.is_some() { 0x08 } else { 0x00 }];
        gz.extend_from_slice(&[0_u8; 6]);
        if let Some(name) = fname {
            gz.extend_from_slice(name.as_bytes());
            gz.push(0);
        }
        gz.extend_from_slice(raw_deflate);
        gz.extend_from_slice(&crc32.to_le_bytes());
        gz.extend_from_slice(&(content.len() as u32).to_le_bytes());
        gz
    }

    #[test]
    fn extracts_raw_srt_ass_vtt_and_strips_bom() {
        let mut bom_srt = vec![0xEF, 0xBB, 0xBF];
        bom_srt.extend_from_slice(SAMPLE_VI_SRT.as_bytes());
        let srt = extract_subtitle(&bom_srt, None).unwrap();
        assert_eq!(srt.format, "srt");
        assert_eq!(std::str::from_utf8(&srt.bytes).unwrap(), SAMPLE_VI_SRT);

        let ass = extract_subtitle(SAMPLE_EN_ASS.as_bytes(), None).unwrap();
        assert_eq!(ass.format, "ass");

        let vtt = extract_subtitle(SAMPLE_VTT.as_bytes(), None).unwrap();
        assert_eq!(vtt.format, "vtt");
    }

    #[test]
    fn converts_utf16_le_vietnamese_srt_to_utf8() {
        let mut utf16 = vec![0xFF, 0xFE];
        for unit in SAMPLE_VI_SRT.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let payload = extract_subtitle(&utf16, None).unwrap();
        assert_eq!(payload.format, "srt");
        assert_eq!(std::str::from_utf8(&payload.bytes).unwrap(), SAMPLE_VI_SRT);
    }

    #[test]
    fn extracts_gzip_subtitle_and_blocks_gzip_bomb() {
        let gz = build_gzip_from_zip_deflate(SAMPLE_VI_SRT.as_bytes(), Some("movie.vi.srt"));
        let extracted = extract_subtitle(&gz, None).unwrap();
        assert_eq!(extracted.format, "srt");
        assert_eq!(
            std::str::from_utf8(&extracted.bytes).unwrap(),
            SAMPLE_VI_SRT
        );

        let big = SAMPLE_VI_SRT.repeat(40);
        let mut bomb_gz = build_gzip_from_zip_deflate(big.as_bytes(), None);
        let len = bomb_gz.len();
        // Forge a tiny 32-byte ISIZE trailer to simulate a lied-size gzip bomb.
        bomb_gz[len - 4..].copy_from_slice(&32_u32.to_le_bytes());
        let err = extract_subtitle_with_limit(&bomb_gz, None, 512).unwrap_err();
        assert!(err.message().contains("limit"));
    }

    #[test]
    fn zip_selects_matching_sxxexx_over_larger_other_episodes() {
        let ep1_large = format!("{SAMPLE_VI_SRT}\n{}", SAMPLE_VI_SRT.repeat(3));
        let ep2_target = "1\n00:00:02,000 --> 00:00:05,000\nTập 2 chính xác!\n";
        let ep3_large = format!("{SAMPLE_VI_SRT}\n{}", SAMPLE_VI_SRT.repeat(4));
        let zip_bytes = build_zip(&[
            ("__MACOSX/._Show.S01E02.srt", SAMPLE_VI_SRT.as_bytes()),
            ("README.nfo", b"Downloaded from Subdl"),
            ("Show.S01E01.1080p.srt", ep1_large.as_bytes()),
            ("Show.S01E02.1080p.vi.srt", ep2_target.as_bytes()),
            ("Show.S01E03.1080p.srt", ep3_large.as_bytes()),
        ]);

        let target = EpisodeTag {
            season: 1,
            episode: 2,
        };
        let payload = extract_subtitle(&zip_bytes, Some(target)).unwrap();
        assert_eq!(payload.format, "srt");
        assert_eq!(std::str::from_utf8(&payload.bytes).unwrap(), ep2_target);

        let missing = EpisodeTag {
            season: 1,
            episode: 9,
        };
        let err = extract_subtitle(&zip_bytes, Some(missing)).unwrap_err();
        assert_eq!(err.class(), &flasharr_core::domain::ErrorClass::NotFound);
    }

    #[test]
    fn zip_picks_largest_valid_subtitle_and_rejects_html_and_zip_bombs() {
        let small_sample = "1\n00:00:01,000 --> 00:00:02,000\nSample\n";
        let full_movie = SAMPLE_VI_SRT;
        let html_fake = "<!DOCTYPE html><html><body><!-- 00:00:01 -->Error</body></html>";
        let zip_bytes = build_zip(&[
            ("sample.srt", small_sample.as_bytes()),
            ("fake.srt", html_fake.as_bytes()),
            ("Movie.2024.1080p.vi.srt", full_movie.as_bytes()),
        ]);
        let payload = extract_subtitle(&zip_bytes, None).unwrap();
        assert_eq!(std::str::from_utf8(&payload.bytes).unwrap(), full_movie);

        let html_comment = b"<!-- 00:01 -->\n<div>Rate limit exceeded</div>";
        assert!(extract_subtitle(html_comment, None).is_err());

        let bomb_payload = vec![b'A'; 4096];
        let bomb_zip = build_zip(&[("huge.srt", &bomb_payload)]);
        let err = extract_subtitle_with_limit(&bomb_zip, None, 1024).unwrap_err();
        assert!(err.message().contains("limit"));
    }
}
