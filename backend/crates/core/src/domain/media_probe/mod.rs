//! Pure-Rust media container header probe & malware safety guard.
//!
//! Inspects Matroska (`.mkv`), WebM (`.webm`), ISO-BMFF (`.mp4`, `.m4v`, `.mov`),
//! AVI and MPEG-TS headers using only `std::io::{Read, Seek}` (zero `ffprobe`,
//! zero C/FFmpeg bindings), while rejecting executables, scripts and HTML error
//! pages disguised as video files.

pub mod ebml;
pub mod mp4;
pub mod safety;

use std::{
    fs::File,
    io::{BufReader, Cursor, Read, Seek, SeekFrom},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::domain::error::CoreError;
pub use safety::ProbeSafetyError;

/// Detected outer media container format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerFormat {
    /// Matroska (`.mkv`, `.mka`, `.mks`).
    #[serde(alias = "Matroska")]
    Matroska,
    /// WebM (`.webm`).
    #[serde(rename = "webm", alias = "web_m", alias = "WebM")]
    WebM,
    /// ISO Base Media File Format / QuickTime (`.mp4`, `.m4v`, `.mov`).
    #[serde(alias = "Mp4")]
    Mp4,
    /// MPEG-2 Transport Stream (`.ts`, `.m2ts`).
    #[serde(alias = "mpegts", alias = "MpegTs")]
    MpegTs,
    /// Audio Video Interleave (`RIFF....AVI `).
    #[serde(alias = "Avi")]
    Avi,
    /// Unrecognized non-dangerous binary/data format.
    #[default]
    #[serde(alias = "Unknown")]
    Unknown,
}

/// Probed metadata for a video stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoTrackInfo {
    /// Canonical codec name (`"H.264"`, `"HEVC"`, `"AV1"`, `"VP9"`, `"DolbyVision"`, ...).
    pub codec: String,
    /// Coded pixel width.
    pub width: u32,
    /// Coded pixel height.
    pub height: u32,
    /// Optional dynamic-range hint (`"DolbyVision"`, `"HDR10"`, `"HLG"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_hint: Option<String>,
}

/// Probed metadata for an audio stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioTrackInfo {
    /// Canonical codec name (`"EAC3"`, `"AC3"`, `"AAC"`, `"TrueHD"`, `"DTS"`, `"FLAC"`, `"Opus"`, ...).
    pub codec: String,
    /// Channel count (e.g. `2` stereo, `6` 5.1, `8` 7.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    /// Container language tag (`"vie"`, `"vi"`, `"eng"`, ...), `None` if undetermined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Optional human-readable stream title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Probed metadata for an embedded subtitle stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleTrackInfo {
    /// Canonical subtitle format (`"SRT"`, `"ASS"`, `"PGS"`, `"tx3g"`, `"wvtt"`, `"stpp"`, ...).
    pub codec: String,
    /// Container language tag (`"vie"`, `"vi"`, `"eng"`, ...), `None` if undetermined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Optional human-readable track title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// True when the track is flagged for forced foreign-dialogue overlays only.
    #[serde(default)]
    pub forced: bool,
    /// True when the track carries SDH / Closed-Caption hearing-impaired cues.
    #[serde(default)]
    pub hearing_impaired: bool,
}

/// Complete container & track header report produced by [`probe_reader`] / [`probe_path`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaProbeReport {
    /// Detected container format.
    pub container: ContainerFormat,
    /// Ordered video tracks discovered in container headers.
    #[serde(default)]
    pub video_tracks: Vec<VideoTrackInfo>,
    /// Ordered audio tracks discovered in container headers.
    #[serde(default)]
    pub audio_tracks: Vec<AudioTrackInfo>,
    /// Ordered embedded subtitle tracks discovered in container headers.
    #[serde(default)]
    pub subtitle_tracks: Vec<SubtitleTrackInfo>,
}

impl MediaProbeReport {
    /// Returns `true` if at least one embedded subtitle track matches `iso2_or_3`
    /// after normalizing ISO-639-1 / ISO-639-2 / BCP-47 tags (e.g. `"vi"` == `"vie"` == `"vi-VN"`,
    /// `"en"` == `"eng"` == `"en-US"`).
    pub fn has_embedded_subtitle_lang(&self, iso2_or_3: &str) -> bool {
        let Some(target) = canonical_lang_key(iso2_or_3) else {
            return false;
        };
        self.subtitle_tracks
            .iter()
            .filter_map(|t| t.language.as_deref())
            .filter_map(canonical_lang_key)
            .any(|lang| lang == target)
    }

    /// Returns `true` if at least one embedded audio track matches `iso2_or_3`.
    pub fn has_audio_lang(&self, iso2_or_3: &str) -> bool {
        let Some(target) = canonical_lang_key(iso2_or_3) else {
            return false;
        };
        self.audio_tracks
            .iter()
            .filter_map(|t| t.language.as_deref())
            .filter_map(canonical_lang_key)
            .any(|lang| lang == target)
    }

    /// Classifies the primary video track's dimensions into `"2160p"`, `"1080p"`,
    /// `"720p"`, or `"SD"` (accounting for widescreen cinema-scope aspect ratios).
    /// Returns `None` when no video track with non-zero dimensions is present.
    pub fn primary_resolution_label(&self) -> Option<&'static str> {
        let track = self
            .video_tracks
            .iter()
            .find(|v| v.width > 0 || v.height > 0)?;
        if track.width >= 3800 || track.height >= 2000 {
            Some("2160p")
        } else if track.width >= 1900 || track.height >= 1000 {
            Some("1080p")
        } else if track.width >= 1200 || track.height >= 700 {
            Some("720p")
        } else {
            Some("SD")
        }
    }
}

/// Failure raised while probing a media stream or path.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// Rejected by the executable/script/HTML malware guard.
    #[error("media safety check failed: {0}")]
    Safety(#[from] ProbeSafetyError),
    /// Underlying stream/file I/O error.
    #[error("I/O error while probing media: {0}")]
    Io(#[from] std::io::Error),
    /// Container magic matched MKV/WebM or MP4, but header structure was corrupt.
    #[error("malformed {container:?} container header: {reason}")]
    MalformedContainer {
        /// Container whose parser rejected the header.
        container: ContainerFormat,
        /// Human-readable corruption detail.
        reason: String,
    },
}

impl From<ProbeError> for CoreError {
    fn from(err: ProbeError) -> Self {
        match err {
            ProbeError::Safety(s) => s.into(),
            ProbeError::MalformedContainer { container, reason } => {
                Self::invalid(format!("malformed {container:?} container: {reason}"))
            }
            ProbeError::Io(io_err) => {
                if io_err.kind() == std::io::ErrorKind::NotFound {
                    Self::not_found(io_err.to_string())
                } else {
                    Self::transient(io_err.to_string())
                }
            }
        }
    }
}

/// Probes an on-disk file path, enforcing filename extension and header safety checks first.
pub fn probe_path(path: &Path) -> Result<MediaProbeReport, ProbeError> {
    safety::check_path_safety(path)?;
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(8 * 1024, file);
    let hint = path.file_name().and_then(|n| n.to_str());
    probe_reader(&mut reader, hint)
}

/// Probes an in-memory byte slice, enforcing optional filename and header safety checks.
pub fn probe_bytes(
    bytes: &[u8],
    filename_hint: Option<&str>,
) -> Result<MediaProbeReport, ProbeError> {
    let mut cursor = Cursor::new(bytes);
    probe_reader(&mut cursor, filename_hint)
}

/// Probes any seekable stream (`Read + Seek`) in `< 1 ms` using bounded header reads.
pub fn probe_reader<R: Read + Seek>(
    reader: &mut R,
    filename_hint: Option<&str>,
) -> Result<MediaProbeReport, ProbeError> {
    if let Some(name) = filename_hint {
        safety::check_filename_safety(name)?;
    }
    reader.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; 512];
    let n = read_up_to(reader, &mut head)?;
    let prefix = head.get(..n).unwrap_or(&[]);
    safety::check_header_safety(prefix)?;

    match detect_container(prefix) {
        ContainerFormat::Matroska | ContainerFormat::WebM => ebml::probe_ebml(reader),
        ContainerFormat::Mp4 => mp4::probe_mp4(reader),
        other => Ok(MediaProbeReport {
            container: other,
            ..MediaProbeReport::default()
        }),
    }
}

/// Classifies a container from its leading magic bytes (up to 512 bytes recommended).
pub fn detect_container(head: &[u8]) -> ContainerFormat {
    if head.starts_with(&ebml::EBML_MAGIC) {
        let peek = head.get(..64).unwrap_or(head);
        if peek.windows(4).any(|w| w.eq_ignore_ascii_case(b"webm")) {
            return ContainerFormat::WebM;
        }
        return ContainerFormat::Matroska;
    }
    if is_avi_magic(head) {
        return ContainerFormat::Avi;
    }
    if is_mp4_magic(head) {
        return ContainerFormat::Mp4;
    }
    if is_mpeg_ts_magic(head) {
        return ContainerFormat::MpegTs;
    }
    ContainerFormat::Unknown
}

fn is_avi_magic(head: &[u8]) -> bool {
    let (Some(riff), Some(kind)) = (head.get(0..4), head.get(8..12)) else {
        return false;
    };
    riff == b"RIFF" && (kind == b"AVI " || kind == b"AVIX")
}

fn is_mp4_magic(head: &[u8]) -> bool {
    let (Some(sz_bytes), Some(fourcc_slice)) = (head.get(0..4), head.get(4..8)) else {
        return false;
    };
    let size32 = u32::from_be_bytes([sz_bytes[0], sz_bytes[1], sz_bytes[2], sz_bytes[3]]);
    if (2..=7).contains(&size32) {
        return false;
    }
    let fourcc = [
        fourcc_slice[0],
        fourcc_slice[1],
        fourcc_slice[2],
        fourcc_slice[3],
    ];
    if matches!(&fourcc, b"ftyp" | b"styp" | b"moov") {
        return true;
    }
    (size32 == 1 || size32 >= 8)
        && matches!(
            &fourcc,
            b"free" | b"skip" | b"wide" | b"mdat" | b"pdin" | b"uuid"
        )
}

fn is_mpeg_ts_magic(head: &[u8]) -> bool {
    if head.len() >= 189 && head.first() == Some(&0x47) && head.get(188) == Some(&0x47) {
        return head.len() < 377 || head.get(376) == Some(&0x47);
    }
    if head.len() == 188 && head.first() == Some(&0x47) {
        return head.get(3).is_some_and(|b| (b & 0x30) != 0);
    }
    if head.len() >= 197 && head.get(4) == Some(&0x47) && head.get(196) == Some(&0x47) {
        return head.len() < 389 || head.get(388) == Some(&0x47);
    }
    false
}

fn read_up_to<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, std::io::Error> {
    let mut filled = 0usize;
    while filled < buf.len() {
        let dst = buf.get_mut(filled..).unwrap_or(&mut []);
        match reader.read(dst)? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

pub(crate) fn normalize_raw_lang(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches('\0').trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "und" | "mul" | "mis" | "zxx" | "000") {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Normalizes an ISO-639-1 (2-letter), ISO-639-2/B or 2/T (3-letter), or BCP-47 tag
/// into a canonical lowercase language code so `"vi"`, `"vie"`, and `"vi-VN"` match.
pub fn canonical_lang_key(raw: &str) -> Option<&'static str> {
    let primary = raw.trim().split(['-', '_']).next().unwrap_or("").trim();
    if primary.is_empty() {
        return None;
    }
    let lower = primary.to_ascii_lowercase();
    iso639_table(&lower)
}

fn iso639_table(code: &str) -> Option<&'static str> {
    let mapped = match code {
        "und" | "mul" | "mis" | "zxx" => return None,
        "vi" | "vie" => "vi",
        "en" | "eng" => "en",
        "ja" | "jpn" => "ja",
        "ko" | "kor" => "ko",
        "zh" | "zho" | "chi" | "cmn" => "zh",
        "yue" => "yue",
        "fr" | "fra" | "fre" => "fr",
        "de" | "deu" | "ger" => "de",
        "es" | "spa" => "es",
        "pt" | "por" => "pt",
        "it" | "ita" => "it",
        "ru" | "rus" => "ru",
        "th" | "tha" => "th",
        "id" | "ind" => "id",
        "ms" | "msa" | "may" => "ms",
        "ar" | "ara" => "ar",
        "hi" | "hin" => "hi",
        "tr" | "tur" => "tr",
        "pl" | "pol" => "pl",
        "nl" | "nld" | "dut" => "nl",
        "sv" | "swe" => "sv",
        "no" | "nor" | "nob" | "nno" => "no",
        "da" | "dan" => "da",
        "fi" | "fin" => "fi",
        "cs" | "ces" | "cze" => "cs",
        "hu" | "hun" => "hu",
        "ro" | "ron" | "rum" => "ro",
        "el" | "ell" | "gre" => "el",
        "he" | "heb" => "he",
        "uk" | "ukr" => "uk",
        "fa" | "fas" | "per" => "fa",
        "tl" | "tgl" | "fil" => "tl",
        _ => return None,
    };
    Some(mapped)
}

pub(crate) fn is_sdh_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    if lower.contains("hearing impaired") {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| matches!(tok, "sdh" | "cc"))
}

pub(crate) fn is_forced_title(title: &str) -> bool {
    title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok.eq_ignore_ascii_case("forced"))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    // --- Synthetic EBML / MKV & WebM builders ---

    fn ebml_vint_size(len: u64) -> Vec<u8> {
        if len < 0x7F {
            vec![0x80 | (len as u8)]
        } else if len < 0x3FFF {
            vec![0x40 | ((len >> 8) as u8), (len & 0xFF) as u8]
        } else if len < 0x1F_FFFF {
            vec![
                0x20 | ((len >> 16) as u8),
                ((len >> 8) & 0xFF) as u8,
                (len & 0xFF) as u8,
            ]
        } else {
            let mut out = vec![0x01];
            for shift in (0..7).rev() {
                out.push(((len >> (shift * 8)) & 0xFF) as u8);
            }
            out
        }
    }

    fn ebml_el(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::from(id);
        out.extend_from_slice(&ebml_vint_size(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    fn ebml_uint(id: &[u8], val: u64) -> Vec<u8> {
        let bytes = if val <= 0xFF {
            vec![val as u8]
        } else if val <= 0xFFFF {
            (val as u16).to_be_bytes().to_vec()
        } else {
            (val as u32).to_be_bytes().to_vec()
        };
        ebml_el(id, &bytes)
    }

    fn ebml_header(doc_type: &str) -> Vec<u8> {
        let mut body = ebml_uint(&[0x42, 0x86], 1);
        body.extend_from_slice(&ebml_el(&[0x42, 0x82], doc_type.as_bytes()));
        ebml_el(&[0x1A, 0x45, 0xDF, 0xA3], &body)
    }

    fn mkv_video_track(
        codec: &str,
        w: u64,
        h: u64,
        transfer: Option<u64>,
        dv_block_add: bool,
    ) -> Vec<u8> {
        let mut video = ebml_uint(&[0xB0], w);
        video.extend_from_slice(&ebml_uint(&[0xBA], h));
        if let Some(tr) = transfer {
            let colour = ebml_uint(&[0x55, 0xBA], tr);
            video.extend_from_slice(&ebml_el(&[0x55, 0xB0], &colour));
        }
        let mut entry = ebml_uint(&[0x83], 1);
        entry.extend_from_slice(&ebml_el(&[0x86], codec.as_bytes()));
        entry.extend_from_slice(&ebml_el(&[0xE0], &video));
        if dv_block_add {
            let mapping = ebml_uint(&[0x41, 0xE7], 0x6476_6343);
            entry.extend_from_slice(&ebml_el(&[0x41, 0xE4], &mapping));
        }
        ebml_el(&[0xAE], &entry)
    }

    fn mkv_audio_track(codec: &str, channels: u64, lang: &str, name: Option<&str>) -> Vec<u8> {
        let audio = ebml_uint(&[0x9F], channels);
        let mut entry = ebml_uint(&[0x83], 2);
        entry.extend_from_slice(&ebml_el(&[0x86], codec.as_bytes()));
        entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang.as_bytes()));
        if let Some(n) = name {
            entry.extend_from_slice(&ebml_el(&[0x53, 0x6E], n.as_bytes()));
        }
        entry.extend_from_slice(&ebml_el(&[0xE1], &audio));
        ebml_el(&[0xAE], &entry)
    }

    fn mkv_sub_track(
        codec: &str,
        lang: &str,
        bcp47: Option<&str>,
        name: Option<&str>,
        forced: bool,
        hi_flag: bool,
    ) -> Vec<u8> {
        let mut entry = ebml_uint(&[0x83], 17);
        entry.extend_from_slice(&ebml_el(&[0x86], codec.as_bytes()));
        entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang.as_bytes()));
        if let Some(tag) = bcp47 {
            entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9D], tag.as_bytes()));
        }
        if let Some(n) = name {
            entry.extend_from_slice(&ebml_el(&[0x53, 0x6E], n.as_bytes()));
        }
        if forced {
            entry.extend_from_slice(&ebml_uint(&[0x55, 0xAA], 1));
        }
        if hi_flag {
            entry.extend_from_slice(&ebml_uint(&[0x55, 0xAB], 1));
        }
        ebml_el(&[0xAE], &entry)
    }

    // --- Synthetic ISO-BMFF / MP4 builders ---

    fn mp4_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let size = (8 + payload.len()) as u32;
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(fourcc);
        out.extend_from_slice(payload);
        out
    }

    fn pack_mdhd_lang(code: [u8; 3]) -> u16 {
        let c0 = u16::from(code[0] - 0x60);
        let c1 = u16::from(code[1] - 0x60);
        let c2 = u16::from(code[2] - 0x60);
        (c0 << 10) | (c1 << 5) | c2
    }

    fn mp4_mdhd_v0(lang: [u8; 3]) -> Vec<u8> {
        let mut p = vec![0u8; 24];
        let packed = pack_mdhd_lang(lang).to_be_bytes();
        p[20] = packed[0];
        p[21] = packed[1];
        mp4_box(b"mdhd", &p)
    }

    fn mp4_mdhd_v1(lang: [u8; 3]) -> Vec<u8> {
        let mut p = vec![0u8; 36];
        p[0] = 1;
        let packed = pack_mdhd_lang(lang).to_be_bytes();
        p[32] = packed[0];
        p[33] = packed[1];
        mp4_box(b"mdhd", &p)
    }

    fn mp4_hdlr(handler: &[u8; 4]) -> Vec<u8> {
        let mut p = vec![0u8; 25];
        p[8..12].copy_from_slice(handler);
        mp4_box(b"hdlr", &p)
    }

    fn mp4_stsd(entry_box: &[u8]) -> Vec<u8> {
        let mut p = vec![0, 0, 0, 0, 0, 0, 0, 1];
        p.extend_from_slice(entry_box);
        mp4_box(b"stsd", &p)
    }

    fn mp4_visual_entry(fourcc: &[u8; 4], w: u16, h: u16, extra_boxes: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 78];
        p[24..26].copy_from_slice(&w.to_be_bytes());
        p[26..28].copy_from_slice(&h.to_be_bytes());
        p.extend_from_slice(extra_boxes);
        mp4_box(fourcc, &p)
    }

    fn mp4_audio_entry(fourcc: &[u8; 4], channels: u16) -> Vec<u8> {
        let mut p = vec![0u8; 28];
        p[16..18].copy_from_slice(&channels.to_be_bytes());
        p[18..20].copy_from_slice(&16u16.to_be_bytes());
        mp4_box(fourcc, &p)
    }

    fn mp4_sub_entry(fourcc: &[u8; 4], forced_flag: bool) -> Vec<u8> {
        let mut p = vec![0u8; 16];
        if forced_flag {
            p[8..12].copy_from_slice(&0x8000_0000u32.to_be_bytes());
        }
        mp4_box(fourcc, &p)
    }

    fn mp4_trak(
        mdhd: Vec<u8>,
        handler: &[u8; 4],
        sample_entry: Vec<u8>,
        title: Option<&str>,
    ) -> Vec<u8> {
        let stbl = mp4_box(b"stbl", &mp4_stsd(&sample_entry));
        let minf = mp4_box(b"minf", &stbl);
        let mut mdia_body = mdhd;
        mdia_body.extend_from_slice(&mp4_hdlr(handler));
        mdia_body.extend_from_slice(&minf);
        let mut trak_body = mp4_box(b"mdia", &mdia_body);
        if let Some(t) = title {
            let udta = mp4_box(b"udta", &mp4_box(b"name", t.as_bytes()));
            trak_body.extend_from_slice(&udta);
        }
        mp4_box(b"trak", &trak_body)
    }

    /// Sparse virtual file of arbitrary multi-GiB length that counts exact bytes read.
    struct SparseCountingReader {
        total_len: u64,
        pos: u64,
        bytes_read: u64,
        segments: Vec<(u64, Vec<u8>)>,
    }

    impl SparseCountingReader {
        fn new(total_len: u64, segments: Vec<(u64, Vec<u8>)>) -> Self {
            Self {
                total_len,
                pos: 0,
                bytes_read: 0,
                segments,
            }
        }
    }

    impl Read for SparseCountingReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.pos >= self.total_len {
                return Ok(0);
            }
            let avail =
                usize::try_from((self.total_len - self.pos).min(buf.len() as u64)).unwrap_or(0);
            let dst = &mut buf[..avail];
            dst.fill(0);
            for (seg_start, data) in &self.segments {
                let seg_end = seg_start + (data.len() as u64);
                let read_end = self.pos + (avail as u64);
                if self.pos < seg_end && read_end > *seg_start {
                    let overlap_start = self.pos.max(*seg_start);
                    let overlap_end = read_end.min(seg_end);
                    let dst_off = usize::try_from(overlap_start - self.pos).unwrap();
                    let src_off = usize::try_from(overlap_start - *seg_start).unwrap();
                    let len = usize::try_from(overlap_end - overlap_start).unwrap();
                    dst[dst_off..dst_off + len].copy_from_slice(&data[src_off..src_off + len]);
                }
            }
            self.pos += avail as u64;
            self.bytes_read += avail as u64;
            Ok(avail)
        }
    }

    impl Seek for SparseCountingReader {
        fn seek(&mut self, style: SeekFrom) -> std::io::Result<u64> {
            let next = match style {
                SeekFrom::Start(p) => i128::from(p),
                SeekFrom::End(off) => i128::from(self.total_len) + i128::from(off),
                SeekFrom::Current(off) => i128::from(self.pos) + i128::from(off),
            };
            if next < 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "negative seek",
                ));
            }
            self.pos = u64::try_from(next).unwrap();
            Ok(self.pos)
        }
    }

    // --- Tests ---

    #[test]
    fn probes_synthetic_4k_hevc_hdr_mkv_with_vie_audio_and_vie_eng_subs() {
        let mut tracks = mkv_video_track("V_MPEGH/ISO/HEVC", 3840, 2160, Some(16), false);
        tracks.extend_from_slice(&mkv_audio_track("A_EAC3", 6, "vie", Some("Vietnamese 5.1")));
        tracks.extend_from_slice(&mkv_sub_track(
            "S_TEXT/UTF8",
            "vie",
            None,
            Some("Tiếng Việt"),
            false,
            false,
        ));
        tracks.extend_from_slice(&mkv_sub_track(
            "S_TEXT/UTF8",
            "eng",
            None,
            Some("English [SDH]"),
            false,
            false,
        ));

        let mut seg_body = ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
        seg_body.extend_from_slice(&ebml_el(&[0x1F, 0x43, 0xB6, 0x75], &[0xAA; 256]));

        let mut mkv = ebml_header("matroska");
        mkv.extend_from_slice(&ebml_el(&[0x18, 0x53, 0x80, 0x67], &seg_body));

        let report = probe_bytes(&mkv, Some("Movie.2025.2160p.WEB-DL.mkv")).unwrap();
        assert_eq!(report.container, ContainerFormat::Matroska);
        assert_eq!(report.primary_resolution_label(), Some("2160p"));
        assert_eq!(
            report.video_tracks,
            vec![VideoTrackInfo {
                codec: "HEVC".to_owned(),
                width: 3840,
                height: 2160,
                hdr_hint: Some("HDR10".to_owned()),
            }]
        );
        assert_eq!(report.audio_tracks.len(), 1);
        assert_eq!(report.audio_tracks[0].codec, "EAC3");
        assert_eq!(report.audio_tracks[0].channels, Some(6));
        assert_eq!(report.audio_tracks[0].language.as_deref(), Some("vie"));
        assert!(report.has_audio_lang("vi"));
        assert!(report.has_embedded_subtitle_lang("vi"));
        assert!(report.has_embedded_subtitle_lang("vie"));
        assert!(report.has_embedded_subtitle_lang("en"));
        assert!(report.has_embedded_subtitle_lang("eng"));
        assert!(!report.has_embedded_subtitle_lang("ja"));
        assert_eq!(report.subtitle_tracks[0].codec, "SRT");
        assert!(!report.subtitle_tracks[0].hearing_impaired);
        assert!(report.subtitle_tracks[1].hearing_impaired);
    }

    #[test]
    fn probes_webm_av1_opus_with_bcp47_language_override() {
        let mut tracks = mkv_video_track("V_AV1", 1920, 1080, None, false);
        tracks.extend_from_slice(&mkv_audio_track("A_OPUS", 2, "jpn", None));
        tracks.extend_from_slice(&mkv_sub_track(
            "S_TEXT/WEBVTT",
            "eng",
            Some("vi-VN"),
            None,
            true,
            false,
        ));

        let mut webm = ebml_header("webm");
        webm.extend_from_slice(&ebml_el(
            &[0x18, 0x53, 0x80, 0x67],
            &ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks),
        ));

        let report = probe_bytes(&webm, Some("Clip.webm")).unwrap();
        assert_eq!(report.container, ContainerFormat::WebM);
        assert_eq!(report.primary_resolution_label(), Some("1080p"));
        assert_eq!(report.video_tracks[0].codec, "AV1");
        assert_eq!(report.audio_tracks[0].codec, "Opus");
        assert_eq!(report.subtitle_tracks[0].codec, "WebVTT");
        assert!(report.subtitle_tracks[0].forced);
        assert!(report.has_embedded_subtitle_lang("vi"));
        assert!(!report.has_embedded_subtitle_lang("en"));
    }

    #[test]
    fn probes_streaming_unknown_size_mkv_and_full_codec_matrix() {
        let mut tracks = mkv_video_track("V_MPEG4/ISO/AVC", 1280, 720, Some(18), false);
        tracks.extend_from_slice(&mkv_video_track(
            "V_MPEGH/ISO/HEVC",
            3840,
            1606,
            Some(16),
            true,
        ));
        for (codec, expected) in [
            ("A_AC3", "AC3"),
            ("A_DTS", "DTS"),
            ("A_DTS/LOSSLESS", "DTS-HD"),
            ("A_TRUEHD", "TrueHD"),
            ("A_AAC/MPEG4/LC", "AAC"),
            ("A_FLAC", "FLAC"),
        ] {
            let _ = expected;
            tracks.extend_from_slice(&mkv_audio_track(codec, 2, "eng", None));
        }
        tracks.extend_from_slice(&mkv_sub_track(
            "S_TEXT/ASS",
            "vie",
            None,
            None,
            false,
            false,
        ));
        tracks.extend_from_slice(&mkv_sub_track("S_HDMV/PGS", "eng", None, None, false, true));

        let mut stream = ebml_header("matroska");
        // Segment with 8-byte unknown-size VINT (0x01FF_FFFF_FFFF_FFFF)
        stream.extend_from_slice(&[
            0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ]);
        stream.extend_from_slice(&ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks));

        let report = probe_bytes(&stream, None).unwrap();
        assert_eq!(report.video_tracks[0].codec, "H.264");
        assert_eq!(report.video_tracks[0].hdr_hint.as_deref(), Some("HLG"));
        assert_eq!(
            report.video_tracks[1].hdr_hint.as_deref(),
            Some("DolbyVision")
        );
        let audio_codecs: Vec<&str> = report
            .audio_tracks
            .iter()
            .map(|a| a.codec.as_str())
            .collect();
        assert_eq!(
            audio_codecs,
            vec!["AC3", "DTS", "DTS-HD", "TrueHD", "AAC", "FLAC"]
        );
        assert_eq!(report.subtitle_tracks[0].codec, "ASS");
        assert_eq!(report.subtitle_tracks[1].codec, "PGS");
        assert!(report.subtitle_tracks[1].hearing_impaired);
    }

    #[test]
    fn probes_50_gib_mkv_skipping_cluster_in_under_256_kib() {
        const FIFTY_GIB: u64 = 50 * 1024 * 1024 * 1024;
        let cluster_payload_len: u64 = FIFTY_GIB - 4096;

        let tracks_el = ebml_el(
            &[0x16, 0x54, 0xAE, 0x6B],
            &mkv_video_track("V_MPEGH/ISO/HEVC", 3840, 2160, Some(16), false),
        );

        let mut cluster_hdr = vec![0x1F, 0x43, 0xB6, 0x75];
        cluster_hdr.extend_from_slice(&ebml_vint_size(cluster_payload_len));
        let seg_payload_len =
            (cluster_hdr.len() as u64) + cluster_payload_len + (tracks_el.len() as u64);

        let mut head = ebml_header("matroska");
        // Segment header spanning 50 GiB (Cluster + Tracks)
        head.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
        head.extend_from_slice(&ebml_vint_size(seg_payload_len));
        let seg_data_start = head.len() as u64;
        let tracks_offset = seg_data_start + (cluster_hdr.len() as u64) + cluster_payload_len;

        head.extend_from_slice(&cluster_hdr);
        let mut virtual_mkv = SparseCountingReader::new(
            tracks_offset + (tracks_el.len() as u64),
            vec![(0, head), (tracks_offset, tracks_el)],
        );

        let started = Instant::now();
        let report = probe_reader(&mut virtual_mkv, Some("Remux.50GB.mkv")).unwrap();
        let elapsed = started.elapsed();

        assert_eq!(report.container, ContainerFormat::Matroska);
        assert_eq!(report.primary_resolution_label(), Some("2160p"));
        assert!(
            virtual_mkv.bytes_read < 256 * 1024,
            "expected < 256 KiB read, got {}",
            virtual_mkv.bytes_read
        );
        assert!(elapsed.as_millis() < 50, "probe took {elapsed:?}");
    }

    #[test]
    fn probes_50_gib_mkv_via_seek_head_jump_to_tracks() {
        const FIFTY_GIB: u64 = 50 * 1024 * 1024 * 1024;
        let tracks_rel_pos: u64 = FIFTY_GIB - 2048;

        let mut seek_entry = ebml_el(&[0x53, 0xAB], &[0x16, 0x54, 0xAE, 0x6B]);
        seek_entry.extend_from_slice(&ebml_el(&[0x53, 0xAC], &tracks_rel_pos.to_be_bytes()));
        let seek_head = ebml_el(
            &[0x11, 0x4D, 0x9B, 0x74],
            &ebml_el(&[0x4D, 0xBB], &seek_entry),
        );

        let mut head = ebml_header("matroska");
        head.extend_from_slice(&[
            0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ]);
        let seg_data_start = head.len() as u64;
        head.extend_from_slice(&seek_head);
        // Unknown-size Cluster right after SeekHead; SeekHead must jump directly to Tracks!
        head.extend_from_slice(&[
            0x1F, 0x43, 0xB6, 0x75, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ]);

        let tracks_el = ebml_el(
            &[0x16, 0x54, 0xAE, 0x6B],
            &mkv_sub_track("S_TEXT/UTF8", "vie", None, None, false, false),
        );
        let mut virtual_mkv = SparseCountingReader::new(
            FIFTY_GIB,
            vec![(0, head), (seg_data_start + tracks_rel_pos, tracks_el)],
        );

        let report = probe_reader(&mut virtual_mkv, None).unwrap();
        assert!(report.has_embedded_subtitle_lang("vi"));
        assert!(virtual_mkv.bytes_read < 4096);
    }

    #[test]
    fn probes_synthetic_mp4_ftyp_mdat_moov_4k_hvc1_eac3_vie_and_tx3g_subs() {
        let ftyp = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso2mp41");
        let mdat = mp4_box(b"mdat", &[0x11; 512]);

        let colr_pq = mp4_box(b"colr", b"nclx\x00\x09\x00\x10\x00\x09\x80");
        let v_trak = mp4_trak(
            mp4_mdhd_v0(*b"und"),
            b"vide",
            mp4_visual_entry(b"hvc1", 3840, 2160, &colr_pq),
            None,
        );
        let a_trak = mp4_trak(
            mp4_mdhd_v0(*b"vie"),
            b"soun",
            mp4_audio_entry(b"ec-3", 6),
            Some("Thuyết Minh 5.1"),
        );
        let s_vie = mp4_trak(
            mp4_mdhd_v0(*b"vie"),
            b"sbtl",
            mp4_sub_entry(b"tx3g", false),
            Some("Vietnamese"),
        );
        let s_eng = mp4_trak(
            mp4_mdhd_v1(*b"eng"),
            b"sbtl",
            mp4_sub_entry(b"tx3g", false),
            Some("English"),
        );

        let mut moov_body = v_trak;
        moov_body.extend_from_slice(&a_trak);
        moov_body.extend_from_slice(&s_vie);
        moov_body.extend_from_slice(&s_eng);
        let moov = mp4_box(b"moov", &moov_body);

        let mut mp4_bytes = ftyp;
        mp4_bytes.extend_from_slice(&mdat);
        mp4_bytes.extend_from_slice(&moov);

        let report = probe_bytes(&mp4_bytes, Some("Film.2025.2160p.mp4")).unwrap();
        assert_eq!(report.container, ContainerFormat::Mp4);
        assert_eq!(report.primary_resolution_label(), Some("2160p"));
        assert_eq!(
            report.video_tracks,
            vec![VideoTrackInfo {
                codec: "HEVC".to_owned(),
                width: 3840,
                height: 2160,
                hdr_hint: Some("HDR10".to_owned()),
            }]
        );
        assert_eq!(report.audio_tracks.len(), 1);
        assert_eq!(report.audio_tracks[0].codec, "EAC3");
        assert_eq!(report.audio_tracks[0].channels, Some(6));
        assert_eq!(report.audio_tracks[0].language.as_deref(), Some("vie"));
        assert_eq!(
            report.audio_tracks[0].title.as_deref(),
            Some("Thuyết Minh 5.1")
        );
        assert!(report.has_embedded_subtitle_lang("vi"));
        assert!(report.has_embedded_subtitle_lang("vie"));
        assert!(report.has_embedded_subtitle_lang("en"));
        assert!(report.has_embedded_subtitle_lang("eng"));
        assert_eq!(report.subtitle_tracks[0].codec, "tx3g");
    }

    #[test]
    fn probes_faststart_mp4_moov_before_mdat_and_full_mp4_codec_matrix() {
        let ftyp = mp4_box(b"ftyp", b"mp42\x00\x00\x00\x00mp42isom");
        let mut moov_body = Vec::new();
        for (fourcc, w, h) in [
            (b"avc1", 1920, 800),
            (b"dvh1", 3840, 2160),
            (b"av01", 1280, 720),
            (b"vp09", 854, 480),
        ] {
            moov_body.extend_from_slice(&mp4_trak(
                mp4_mdhd_v0(*b"und"),
                b"vide",
                mp4_visual_entry(fourcc, w, h, &[]),
                None,
            ));
        }
        for (fourcc, ch) in [(b"mp4a", 2), (b"ac-3", 6), (b"Opus", 2), (b"fLaC", 2)] {
            moov_body.extend_from_slice(&mp4_trak(
                mp4_mdhd_v0(*b"jpn"),
                b"soun",
                mp4_audio_entry(fourcc, ch),
                None,
            ));
        }
        moov_body.extend_from_slice(&mp4_trak(
            mp4_mdhd_v0(*b"vie"),
            b"text",
            mp4_sub_entry(b"wvtt", false),
            None,
        ));
        moov_body.extend_from_slice(&mp4_trak(
            mp4_mdhd_v1(*b"eng"),
            b"clcp",
            mp4_sub_entry(b"stpp", true),
            Some("English [Forced]"),
        ));

        let mut mp4_bytes = ftyp;
        mp4_bytes.extend_from_slice(&mp4_box(b"moov", &moov_body));
        mp4_bytes.extend_from_slice(&mp4_box(b"mdat", &[0xFF; 128]));

        let report = probe_bytes(&mp4_bytes, Some("FastStart.m4v")).unwrap();
        let v_codecs: Vec<&str> = report
            .video_tracks
            .iter()
            .map(|v| v.codec.as_str())
            .collect();
        assert_eq!(v_codecs, vec!["H.264", "DolbyVision", "AV1", "VP9"]);
        assert_eq!(
            report.video_tracks[1].hdr_hint.as_deref(),
            Some("DolbyVision")
        );
        assert_eq!(report.primary_resolution_label(), Some("1080p"));

        let a_codecs: Vec<&str> = report
            .audio_tracks
            .iter()
            .map(|a| a.codec.as_str())
            .collect();
        assert_eq!(a_codecs, vec!["AAC", "AC3", "Opus", "FLAC"]);
        assert!(report.has_audio_lang("ja"));

        assert_eq!(report.subtitle_tracks[0].codec, "wvtt");
        assert_eq!(report.subtitle_tracks[1].codec, "stpp");
        assert!(report.subtitle_tracks[1].forced);
        assert!(report.subtitle_tracks[1].hearing_impaired);
    }

    #[test]
    fn probes_40_gib_mp4_with_largesize64_mdat_before_moov_in_under_8_kib() {
        const FORTY_GIB: u64 = 40 * 1024 * 1024 * 1024;
        let ftyp = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isommp41");
        let moov = mp4_box(
            b"moov",
            &mp4_trak(
                mp4_mdhd_v1(*b"vie"),
                b"vide",
                mp4_visual_entry(b"hev1", 3840, 2160, &[]),
                None,
            ),
        );

        let mdat_offset = ftyp.len() as u64;
        let mdat_size64 = FORTY_GIB;
        let mut mdat_hdr = Vec::with_capacity(16);
        mdat_hdr.extend_from_slice(&1u32.to_be_bytes());
        mdat_hdr.extend_from_slice(b"mdat");
        mdat_hdr.extend_from_slice(&mdat_size64.to_be_bytes());

        let moov_offset = mdat_offset + mdat_size64;
        let total_len = moov_offset + (moov.len() as u64);

        let mut head = ftyp;
        head.extend_from_slice(&mdat_hdr);

        let mut virtual_mp4 =
            SparseCountingReader::new(total_len, vec![(0, head), (moov_offset, moov)]);

        let started = Instant::now();
        let report = probe_reader(&mut virtual_mp4, Some("UltraHD.40GB.mov")).unwrap();
        let elapsed = started.elapsed();

        assert_eq!(report.container, ContainerFormat::Mp4);
        assert_eq!(report.video_tracks[0].codec, "HEVC");
        assert_eq!(report.primary_resolution_label(), Some("2160p"));
        assert!(
            virtual_mp4.bytes_read < 8 * 1024,
            "expected < 8 KiB read, got {}",
            virtual_mp4.bytes_read
        );
        assert!(elapsed.as_millis() < 50, "probe took {elapsed:?}");
    }

    #[test]
    fn unpacks_mdhd_packed_15bit_iso639_codes_including_und() {
        assert_eq!(mp4::unpack_iso639_2t(0x5925), Some(*b"vie"));
        assert_eq!(mp4::unpack_iso639_2t(0x15C7), Some(*b"eng"));
        assert_eq!(mp4::unpack_iso639_2t(0x55C4), Some(*b"und"));
        assert_eq!(mp4::unpack_iso639_2t(0x0000), None);
    }

    #[test]
    fn detects_avi_and_mpeg_ts_and_m2ts_magic_cleanly() {
        let mut avi = b"RIFF".to_vec();
        avi.extend_from_slice(&1024u32.to_be_bytes());
        avi.extend_from_slice(b"AVI LIST");
        assert_eq!(
            probe_bytes(&avi, Some("Classic.avi")).unwrap().container,
            ContainerFormat::Avi
        );

        // Two 188-byte MPEG-TS packets starting with 0x47 sync bytes
        let mut ts = vec![0u8; 376];
        ts[0] = 0x47;
        ts[3] = 0x10;
        ts[188] = 0x47;
        ts[191] = 0x10;
        assert_eq!(
            probe_bytes(&ts, Some("Broadcast.ts")).unwrap().container,
            ContainerFormat::MpegTs
        );

        // Single 188-byte TS packet
        assert_eq!(detect_container(&ts[..188]), ContainerFormat::MpegTs);

        // Two 192-byte Blu-ray BDAV .m2ts packets (4-byte timestamp + 0x47 sync byte)
        let mut m2ts = vec![0u8; 384];
        m2ts[4] = 0x47;
        m2ts[196] = 0x47;
        assert_eq!(
            probe_bytes(&m2ts, Some("00001.m2ts")).unwrap().container,
            ContainerFormat::MpegTs
        );

        // Plain HTTP/text starting with 'G' (0x47) must NOT misclassify as MpegTs
        assert_eq!(
            probe_bytes(b"GET /index.m3u8 HTTP/1.1\r\nHost: example\r\n\r\n", None)
                .unwrap()
                .container,
            ContainerFormat::Unknown
        );
    }

    #[test]
    fn primary_resolution_label_covers_widescreen_4x3_and_empty_cases() {
        let check = |w: u32, h: u32| {
            let r = MediaProbeReport {
                container: ContainerFormat::Matroska,
                video_tracks: vec![VideoTrackInfo {
                    codec: "HEVC".to_owned(),
                    width: w,
                    height: h,
                    hdr_hint: None,
                }],
                ..MediaProbeReport::default()
            };
            r.primary_resolution_label()
        };
        assert_eq!(check(3840, 1600), Some("2160p"));
        assert_eq!(check(2880, 2160), Some("2160p"));
        assert_eq!(check(1920, 804), Some("1080p"));
        assert_eq!(check(1440, 1080), Some("1080p"));
        assert_eq!(check(1280, 534), Some("720p"));
        assert_eq!(check(960, 720), Some("720p"));
        assert_eq!(check(720, 480), Some("SD"));
        assert_eq!(check(0, 0), None);
        assert_eq!(MediaProbeReport::default().primary_resolution_label(), None);
    }

    #[test]
    fn normalizes_iso639_bibliographic_terminologic_and_bcp47_tags() {
        let report = MediaProbeReport {
            container: ContainerFormat::Matroska,
            subtitle_tracks: vec![
                SubtitleTrackInfo {
                    codec: "SRT".to_owned(),
                    language: Some("fre".to_owned()),
                    title: None,
                    forced: false,
                    hearing_impaired: false,
                },
                SubtitleTrackInfo {
                    codec: "SRT".to_owned(),
                    language: Some("zh-Hant".to_owned()),
                    title: None,
                    forced: false,
                    hearing_impaired: false,
                },
                SubtitleTrackInfo {
                    codec: "SRT".to_owned(),
                    language: Some("ger".to_owned()),
                    title: None,
                    forced: false,
                    hearing_impaired: false,
                },
            ],
            ..MediaProbeReport::default()
        };
        assert!(report.has_embedded_subtitle_lang("fr"));
        assert!(report.has_embedded_subtitle_lang("fra"));
        assert!(report.has_embedded_subtitle_lang("zh"));
        assert!(report.has_embedded_subtitle_lang("chi"));
        assert!(report.has_embedded_subtitle_lang("zho"));
        assert!(report.has_embedded_subtitle_lang("de"));
        assert!(report.has_embedded_subtitle_lang("deu"));
        assert!(!report.has_embedded_subtitle_lang("und"));
        assert!(!report.has_embedded_subtitle_lang(""));
    }

    #[test]
    fn probe_entry_points_reject_pe_elf_html_shebang_and_exe_extensions() {
        // Windows PE disguised as .mkv
        let pe_err = probe_bytes(
            b"MZ\x90\x00\x03\x00\x00\x00FakeCodecInstaller",
            Some("Movie.mkv"),
        )
        .unwrap_err();
        assert!(matches!(
            pe_err,
            ProbeError::Safety(ProbeSafetyError::ExecutablePayload { ref format }) if format == "PE/MZ"
        ));

        // Linux ELF disguised as .mp4
        let elf_err =
            probe_bytes(b"\x7FELF\x02\x01\x01\x00payload", Some("Movie.mp4")).unwrap_err();
        assert!(matches!(
            elf_err,
            ProbeError::Safety(ProbeSafetyError::ExecutablePayload { ref format }) if format == "ELF"
        ));

        // Cloudflare HTML error page disguised as .mkv
        let html_err = probe_bytes(
            b"<html><head><title>403 Forbidden</title></head><body>Access denied</body></html>",
            Some("Episode.S01E01.mkv"),
        )
        .unwrap_err();
        assert!(matches!(
            html_err,
            ProbeError::Safety(ProbeSafetyError::HtmlPayload)
        ));

        // Valid MKV header bytes named with .exe extension
        let valid_mkv = ebml_header("matroska");
        let ext_err = probe_bytes(&valid_mkv, Some("Movie.2025.mkv.exe")).unwrap_err();
        assert!(matches!(
            ext_err,
            ProbeError::Safety(ProbeSafetyError::DangerousExtension { ref extension }) if extension == "exe"
        ));
    }

    #[test]
    fn rejects_corrupt_truncated_ebml_and_mp4_without_panicking() {
        // Truncated EBML magic with missing size VINT
        let bad_ebml = probe_bytes(&[0x1A, 0x45, 0xDF, 0xA3], None).unwrap_err();
        assert!(matches!(
            bad_ebml,
            ProbeError::MalformedContainer {
                container: ContainerFormat::Matroska,
                ..
            }
        ));

        // EBML claiming 1 MiB header inside 10-byte slice
        let oversize_ebml =
            probe_bytes(&[0x1A, 0x45, 0xDF, 0xA3, 0x2F, 0xFF, 0xFF, 0x00], None).unwrap_err();
        assert!(matches!(
            oversize_ebml,
            ProbeError::MalformedContainer { .. }
        ));

        // MP4 ftyp box claiming 500 bytes inside a 16-byte buffer
        let mut bad_mp4 = 500u32.to_be_bytes().to_vec();
        bad_mp4.extend_from_slice(b"ftypisom0000");
        let mp4_err = probe_bytes(&bad_mp4, None).unwrap_err();
        assert!(matches!(
            mp4_err,
            ProbeError::MalformedContainer {
                container: ContainerFormat::Mp4,
                ..
            }
        ));
        let core_err: CoreError = mp4_err.into();
        assert!(!core_err.is_retryable());
    }

    #[test]
    fn probe_path_reads_real_file_and_report_round_trips_serde_json() {
        let mut mkv = ebml_header("matroska");
        let tracks = mkv_video_track("V_MPEG4/ISO/AVC", 1920, 1080, None, false);
        mkv.extend_from_slice(&ebml_el(
            &[0x18, 0x53, 0x80, 0x67],
            &ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks),
        ));

        let tmp_path = std::env::temp_dir().join(format!(
            "flasharr_media_probe_test_{}.mkv",
            std::process::id()
        ));
        std::fs::write(&tmp_path, &mkv).unwrap();
        let report = probe_path(&tmp_path).unwrap();
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(report.container, ContainerFormat::Matroska);
        assert_eq!(report.primary_resolution_label(), Some("1080p"));

        let json = serde_json::to_string(&report).unwrap();
        let decoded: MediaProbeReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, report);
    }
}
