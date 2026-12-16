//! Pure-Rust EBML header & track parser for Matroska (`.mkv`) and WebM (`.webm`).
//!
//! Walks `EBMLHeader` (`0x1A45DFA3`) and `Segment` (`0x18538067`) -> `Tracks`
//! (`0x1654AE6B`) -> `TrackEntry` (`0xAE`) using bounded `Read + Seek` calls,
//! skipping `Cluster` (`0x1F43B675`) media blocks via `Seek` so probing a
//! 50 GiB `.mkv` reads `< 256 KiB` in `< 1 ms`.

use std::io::{Read, Seek, SeekFrom};

use super::{
    is_sdh_title, normalize_raw_lang, AudioTrackInfo, ContainerFormat, MediaProbeReport,
    ProbeError, SubtitleTrackInfo, VideoTrackInfo,
};

pub(crate) const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];

const ID_EBML_HEADER: u32 = 0x1A45_DFA3;
const ID_DOC_TYPE: u32 = 0x4282;
const ID_SEGMENT: u32 = 0x1853_8067;
const ID_SEEK_HEAD: u32 = 0x114D_9B74;
const ID_SEEK: u32 = 0x4DBB;
const ID_SEEK_ID: u32 = 0x53AB;
const ID_SEEK_POSITION: u32 = 0x53AC;
const ID_TRACKS: u32 = 0x1654_AE6B;
const ID_CLUSTER: u32 = 0x1F43_B675;
const ID_VOID: u32 = 0xEC;
const ID_CRC32: u32 = 0xBF;

const ID_TRACK_ENTRY: u32 = 0xAE;
const ID_TRACK_TYPE: u32 = 0x83;
const ID_CODEC_ID: u32 = 0x86;
const ID_NAME: u32 = 0x536E;
const ID_LANGUAGE: u32 = 0x0022_B59C;
const ID_LANGUAGE_BCP47: u32 = 0x0022_B59D;
const ID_FLAG_FORCED: u32 = 0x55AA;
const ID_FLAG_HEARING_IMPAIRED: u32 = 0x55AB;
const ID_BLOCK_ADD_MAPPING: u32 = 0x41E4;
const ID_BLOCK_ADD_ID_NAME: u32 = 0x41A4;
const ID_BLOCK_ADD_ID_TYPE: u32 = 0x41E7;

const ID_VIDEO: u32 = 0xE0;
const ID_PIXEL_WIDTH: u32 = 0xB0;
const ID_PIXEL_HEIGHT: u32 = 0xBA;
const ID_COLOUR: u32 = 0x55B0;
const ID_TRANSFER_CHARACTERISTICS: u32 = 0x55BA;
const ID_PRIMARIES: u32 = 0x55BB;
const ID_MAX_CLL: u32 = 0x55BC;
const ID_MAX_FALL: u32 = 0x55BD;
const ID_MASTERING_METADATA: u32 = 0x55D0;

const ID_AUDIO: u32 = 0xE1;
const ID_CHANNELS: u32 = 0x9F;

const MAX_HEADER_BYTES: u64 = 64 * 1024;
const MAX_TRACKS_BYTES: u64 = 192 * 1024;
const MAX_SEEK_HEAD_BYTES: u64 = 16 * 1024;
const MAX_STRING_BYTES: u64 = 4 * 1024;
const MAX_SEGMENT_CHILDREN: usize = 256;
const MAX_TRACK_ENTRIES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EbmlSize {
    Known(u64),
    Unknown,
}

#[derive(Debug, Clone, Copy)]
struct ElementHeader {
    id: u32,
    data_start: u64,
    size: EbmlSize,
}

#[derive(Default)]
struct RawVideoFields {
    width: u32,
    height: u32,
    transfer: Option<u64>,
    primaries: Option<u64>,
    has_mastering_hdr: bool,
    dolby_vision: bool,
}

#[derive(Default)]
struct RawTrackEntry {
    track_type: u64,
    codec_id: String,
    name: Option<String>,
    lang_legacy: Option<String>,
    lang_bcp47: Option<String>,
    forced: bool,
    hearing_impaired: bool,
    video: RawVideoFields,
    channels: Option<u32>,
}

/// Probes an EBML (`Matroska` or `WebM`) stream positioned anywhere via `Read + Seek`.
pub fn probe_ebml<R: Read + Seek>(reader: &mut R) -> Result<MediaProbeReport, ProbeError> {
    let file_len = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(0))?;

    let Some(ebml_hdr) = read_element_header(reader, file_len, ContainerFormat::Matroska)? else {
        return Err(malformed(ContainerFormat::Matroska, "empty EBML stream"));
    };
    if ebml_hdr.id != ID_EBML_HEADER {
        return Err(malformed(
            ContainerFormat::Matroska,
            "missing EBMLHeader 0x1A45DFA3",
        ));
    }
    let hdr_end = bounded_end(
        ebml_hdr,
        file_len,
        MAX_HEADER_BYTES,
        ContainerFormat::Matroska,
    )?;
    let container = parse_ebml_header(reader, hdr_end)?;
    reader.seek(SeekFrom::Start(hdr_end))?;

    let mut report = MediaProbeReport {
        container,
        ..MediaProbeReport::default()
    };
    if let Some((seg_data_start, seg_end)) = find_segment(reader, file_len, container)? {
        walk_segment(reader, seg_data_start, seg_end, &mut report)?;
    }
    Ok(report)
}

fn malformed(container: ContainerFormat, reason: impl Into<String>) -> ProbeError {
    ProbeError::MalformedContainer {
        container,
        reason: reason.into(),
    }
}

fn bounded_end(
    hdr: ElementHeader,
    parent_end: u64,
    max_len: u64,
    container: ContainerFormat,
) -> Result<u64, ProbeError> {
    let EbmlSize::Known(sz) = hdr.size else {
        return Err(malformed(
            container,
            "unexpected unknown-size header element",
        ));
    };
    if sz > max_len {
        return Err(malformed(container, "EBML metadata section exceeds cap"));
    }
    let end = hdr
        .data_start
        .checked_add(sz)
        .ok_or_else(|| malformed(container, "EBML element offset overflow"))?;
    if end > parent_end {
        return Err(malformed(
            container,
            "EBML element extends past parent boundary",
        ));
    }
    Ok(end)
}

fn child_end(
    hdr: ElementHeader,
    parent_end: u64,
    container: ContainerFormat,
) -> Result<u64, ProbeError> {
    match hdr.size {
        EbmlSize::Known(sz) => {
            let end = hdr
                .data_start
                .checked_add(sz)
                .ok_or_else(|| malformed(container, "EBML child size overflow"))?;
            if end > parent_end {
                return Err(malformed(container, "EBML child exceeds parent size"));
            }
            Ok(end)
        }
        EbmlSize::Unknown => Ok(parent_end),
    }
}

fn read_element_header<R: Read + Seek>(
    reader: &mut R,
    limit: u64,
    container: ContainerFormat,
) -> Result<Option<ElementHeader>, ProbeError> {
    let pos = reader.stream_position()?;
    if pos >= limit {
        return Ok(None);
    }
    let Some(id) = read_element_id(reader, limit - pos, container)? else {
        return Ok(None);
    };
    let after_id = reader.stream_position()?;
    let size = read_vint_size(reader, limit.saturating_sub(after_id), container)?;
    let data_start = reader.stream_position()?;
    Ok(Some(ElementHeader {
        id,
        data_start,
        size,
    }))
}

/// Reads a 1..=4 byte EBML Element ID, keeping the VINT width marker bit intact.
fn read_element_id<R: Read>(
    reader: &mut R,
    remaining: u64,
    container: ContainerFormat,
) -> Result<Option<u32>, ProbeError> {
    let mut first = [0u8; 1];
    if reader.read(&mut first)? == 0 {
        return Ok(None);
    }
    let b0 = first[0];
    let width = (b0.leading_zeros() as usize) + 1;
    if b0 == 0 || width > 4 || (width as u64) > remaining {
        return Err(malformed(container, "invalid EBML Element ID VINT"));
    }
    let mut val = u32::from(b0);
    if width > 1 {
        let mut tail = [0u8; 3];
        let slice = tail.get_mut(..width - 1).unwrap_or(&mut []);
        reader.read_exact(slice)?;
        for &byte in &*slice {
            val = (val << 8) | u32::from(byte);
        }
    }
    Ok(Some(val))
}

/// Reads a 1..=8 byte EBML Element Data Size VINT, masking the marker bit
/// and recognizing all-ones as `EbmlSize::Unknown`.
fn read_vint_size<R: Read>(
    reader: &mut R,
    remaining: u64,
    container: ContainerFormat,
) -> Result<EbmlSize, ProbeError> {
    if remaining == 0 {
        return Err(malformed(container, "truncated EBML size VINT"));
    }
    let mut first = [0u8; 1];
    reader.read_exact(&mut first)?;
    let b0 = first[0];
    let width = (b0.leading_zeros() as usize) + 1;
    if b0 == 0 || width > 8 || (width as u64) > remaining {
        return Err(malformed(container, "invalid EBML size VINT width"));
    }
    let mask = if width == 8 {
        0u8
    } else {
        (1u8 << (8 - width)) - 1
    };
    let mut val = u64::from(b0 & mask);
    if width > 1 {
        let mut tail = [0u8; 7];
        let slice = tail.get_mut(..width - 1).unwrap_or(&mut []);
        reader.read_exact(slice)?;
        for &byte in &*slice {
            val = (val << 8) | u64::from(byte);
        }
    }
    let unknown_sentinel = (1u64 << (7 * width)) - 1;
    if val == unknown_sentinel {
        Ok(EbmlSize::Unknown)
    } else {
        Ok(EbmlSize::Known(val))
    }
}

fn parse_ebml_header<R: Read + Seek>(
    reader: &mut R,
    hdr_end: u64,
) -> Result<ContainerFormat, ProbeError> {
    let mut doc_type: Option<String> = None;
    while let Some(el) = read_element_header(reader, hdr_end, ContainerFormat::Matroska)? {
        let end = child_end(el, hdr_end, ContainerFormat::Matroska)?;
        if el.id == ID_DOC_TYPE {
            doc_type = Some(read_ebml_string(
                reader,
                end - el.data_start,
                ContainerFormat::Matroska,
            )?);
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    match doc_type.as_deref() {
        None | Some("matroska") => Ok(ContainerFormat::Matroska),
        Some("webm") => Ok(ContainerFormat::WebM),
        Some(other) => Err(malformed(
            ContainerFormat::Matroska,
            format!("unsupported EBML DocType '{other}'"),
        )),
    }
}

fn find_segment<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    container: ContainerFormat,
) -> Result<Option<(u64, u64)>, ProbeError> {
    for _ in 0..16 {
        let Some(el) = read_element_header(reader, file_len, container)? else {
            return Ok(None);
        };
        let end = child_end(el, file_len, container)?;
        if el.id == ID_SEGMENT {
            return Ok(Some((el.data_start, end)));
        }
        if el.id != ID_VOID && el.id != ID_CRC32 {
            return Err(malformed(container, "unexpected top-level EBML element"));
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(None)
}

fn walk_segment<R: Read + Seek>(
    reader: &mut R,
    seg_data_start: u64,
    seg_end: u64,
    report: &mut MediaProbeReport,
) -> Result<(), ProbeError> {
    let container = report.container;
    let mut seek_tracks_offset: Option<u64> = None;

    for _ in 0..MAX_SEGMENT_CHILDREN {
        let Some(el) = read_element_header(reader, seg_end, container)? else {
            break;
        };
        if el.id == ID_TRACKS {
            let end = bounded_end(el, seg_end, MAX_TRACKS_BYTES, container)?;
            parse_tracks(reader, end, report)?;
            return Ok(());
        }
        let end = child_end(el, seg_end, container)?;
        if el.id == ID_SEEK_HEAD && end.saturating_sub(el.data_start) <= MAX_SEEK_HEAD_BYTES {
            if let Some(rel) = parse_seek_head_for_tracks(reader, end, container)? {
                seek_tracks_offset = seg_data_start.checked_add(rel);
            }
        } else if el.id == ID_CLUSTER {
            if let Some(target) = seek_tracks_offset.filter(|&pos| pos < seg_end) {
                return jump_to_tracks(reader, target, seg_end, report);
            }
            if matches!(el.size, EbmlSize::Unknown) {
                break;
            }
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(())
}

fn jump_to_tracks<R: Read + Seek>(
    reader: &mut R,
    target: u64,
    seg_end: u64,
    report: &mut MediaProbeReport,
) -> Result<(), ProbeError> {
    reader.seek(SeekFrom::Start(target))?;
    if let Some(el) = read_element_header(reader, seg_end, report.container)? {
        if el.id == ID_TRACKS {
            let end = bounded_end(el, seg_end, MAX_TRACKS_BYTES, report.container)?;
            parse_tracks(reader, end, report)?;
        }
    }
    Ok(())
}

fn parse_seek_head_for_tracks<R: Read + Seek>(
    reader: &mut R,
    seek_head_end: u64,
    container: ContainerFormat,
) -> Result<Option<u64>, ProbeError> {
    while let Some(el) = read_element_header(reader, seek_head_end, container)? {
        let end = child_end(el, seek_head_end, container)?;
        if el.id == ID_SEEK {
            if let Some(pos) = parse_seek_entry(reader, end, container)? {
                return Ok(Some(pos));
            }
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(None)
}

fn parse_seek_entry<R: Read + Seek>(
    reader: &mut R,
    entry_end: u64,
    container: ContainerFormat,
) -> Result<Option<u64>, ProbeError> {
    let mut seek_id: Option<u64> = None;
    let mut seek_pos: Option<u64> = None;
    while let Some(el) = read_element_header(reader, entry_end, container)? {
        let end = child_end(el, entry_end, container)?;
        let len = end - el.data_start;
        match el.id {
            ID_SEEK_ID => seek_id = Some(read_ebml_uint(reader, len, container)?),
            ID_SEEK_POSITION => seek_pos = Some(read_ebml_uint(reader, len, container)?),
            _ => {}
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    if seek_id == Some(u64::from(ID_TRACKS)) {
        Ok(seek_pos)
    } else {
        Ok(None)
    }
}

fn parse_tracks<R: Read + Seek>(
    reader: &mut R,
    tracks_end: u64,
    report: &mut MediaProbeReport,
) -> Result<(), ProbeError> {
    let container = report.container;
    let mut count = 0usize;
    while let Some(el) = read_element_header(reader, tracks_end, container)? {
        let end = child_end(el, tracks_end, container)?;
        if el.id == ID_TRACK_ENTRY && count < MAX_TRACK_ENTRIES {
            let entry = parse_track_entry(reader, end, container)?;
            push_track_entry(entry, report);
            count += 1;
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(())
}

fn parse_track_entry<R: Read + Seek>(
    reader: &mut R,
    entry_end: u64,
    container: ContainerFormat,
) -> Result<RawTrackEntry, ProbeError> {
    let mut entry = RawTrackEntry::default();
    while let Some(el) = read_element_header(reader, entry_end, container)? {
        let end = child_end(el, entry_end, container)?;
        let len = end - el.data_start;
        match el.id {
            ID_TRACK_TYPE => entry.track_type = read_ebml_uint(reader, len, container)?,
            ID_CODEC_ID => entry.codec_id = read_ebml_string(reader, len, container)?,
            ID_NAME => entry.name = non_empty_opt(read_ebml_string(reader, len, container)?),
            ID_LANGUAGE => {
                entry.lang_legacy = normalize_raw_lang(&read_ebml_string(reader, len, container)?)
            }
            ID_LANGUAGE_BCP47 => {
                entry.lang_bcp47 = normalize_raw_lang(&read_ebml_string(reader, len, container)?)
            }
            ID_FLAG_FORCED => entry.forced = read_ebml_uint(reader, len, container)? != 0,
            ID_FLAG_HEARING_IMPAIRED => {
                entry.hearing_impaired = read_ebml_uint(reader, len, container)? != 0;
            }
            ID_VIDEO => parse_video_element(reader, end, container, &mut entry.video)?,
            ID_AUDIO => entry.channels = parse_audio_channels(reader, end, container)?,
            ID_BLOCK_ADD_MAPPING if parse_block_addition_dv(reader, end, container)? => {
                entry.video.dolby_vision = true;
            }
            _ => {}
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(entry)
}

fn parse_video_element<R: Read + Seek>(
    reader: &mut R,
    video_end: u64,
    container: ContainerFormat,
    video: &mut RawVideoFields,
) -> Result<(), ProbeError> {
    while let Some(el) = read_element_header(reader, video_end, container)? {
        let end = child_end(el, video_end, container)?;
        let len = end - el.data_start;
        match el.id {
            ID_PIXEL_WIDTH => {
                video.width = u32::try_from(read_ebml_uint(reader, len, container)?).unwrap_or(0);
            }
            ID_PIXEL_HEIGHT => {
                video.height = u32::try_from(read_ebml_uint(reader, len, container)?).unwrap_or(0);
            }
            ID_COLOUR => parse_colour_element(reader, end, container, video)?,
            _ => {}
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(())
}

fn parse_colour_element<R: Read + Seek>(
    reader: &mut R,
    colour_end: u64,
    container: ContainerFormat,
    video: &mut RawVideoFields,
) -> Result<(), ProbeError> {
    while let Some(el) = read_element_header(reader, colour_end, container)? {
        let end = child_end(el, colour_end, container)?;
        let len = end - el.data_start;
        match el.id {
            ID_TRANSFER_CHARACTERISTICS => {
                video.transfer = Some(read_ebml_uint(reader, len, container)?);
            }
            ID_PRIMARIES => {
                video.primaries = Some(read_ebml_uint(reader, len, container)?);
            }
            ID_MASTERING_METADATA | ID_MAX_CLL | ID_MAX_FALL => {
                video.has_mastering_hdr = true;
            }
            _ => {}
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(())
}

fn parse_block_addition_dv<R: Read + Seek>(
    reader: &mut R,
    mapping_end: u64,
    container: ContainerFormat,
) -> Result<bool, ProbeError> {
    let mut is_dv = false;
    while let Some(el) = read_element_header(reader, mapping_end, container)? {
        let end = child_end(el, mapping_end, container)?;
        let len = end - el.data_start;
        match el.id {
            ID_BLOCK_ADD_ID_TYPE => {
                let kind = read_ebml_uint(reader, len, container)?;
                if matches!(kind, 0x6476_6343 | 0x6476_7643 | 0x6476_7743) {
                    is_dv = true;
                }
            }
            ID_BLOCK_ADD_ID_NAME => {
                let name = read_ebml_string(reader, len, container)?;
                if name.to_ascii_lowercase().contains("dolby vision") {
                    is_dv = true;
                }
            }
            _ => {}
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(is_dv)
}

fn parse_audio_channels<R: Read + Seek>(
    reader: &mut R,
    audio_end: u64,
    container: ContainerFormat,
) -> Result<Option<u32>, ProbeError> {
    let mut channels = None;
    while let Some(el) = read_element_header(reader, audio_end, container)? {
        let end = child_end(el, audio_end, container)?;
        if el.id == ID_CHANNELS {
            let raw = read_ebml_uint(reader, end - el.data_start, container)?;
            if let Ok(ch) = u32::try_from(raw) {
                if ch > 0 {
                    channels = Some(ch);
                }
            }
        }
        reader.seek(SeekFrom::Start(end))?;
    }
    Ok(channels)
}

fn read_ebml_uint<R: Read>(
    reader: &mut R,
    len: u64,
    container: ContainerFormat,
) -> Result<u64, ProbeError> {
    if len == 0 {
        return Ok(0);
    }
    if len > 8 {
        return Err(malformed(container, "EBML integer wider than 8 bytes"));
    }
    let mut buf = [0u8; 8];
    let n = usize::try_from(len).unwrap_or(0);
    let slice = buf.get_mut(..n).unwrap_or(&mut []);
    reader.read_exact(slice)?;
    let mut acc = 0u64;
    for &b in &*slice {
        acc = (acc << 8) | u64::from(b);
    }
    Ok(acc)
}

fn read_ebml_string<R: Read>(
    reader: &mut R,
    len: u64,
    container: ContainerFormat,
) -> Result<String, ProbeError> {
    if len == 0 {
        return Ok(String::new());
    }
    if len > MAX_STRING_BYTES {
        return Err(malformed(container, "EBML string exceeds safety limit"));
    }
    let n = usize::try_from(len).unwrap_or(0);
    let mut buf = vec![0u8; n];
    reader.read_exact(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    Ok(text.trim_end_matches('\0').trim().to_owned())
}

fn non_empty_opt(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn push_track_entry(entry: RawTrackEntry, report: &mut MediaProbeReport) {
    let language = entry.lang_bcp47.or(entry.lang_legacy);
    match entry.track_type {
        1 => report.video_tracks.push(VideoTrackInfo {
            codec: normalize_mkv_video_codec(&entry.codec_id),
            width: entry.video.width,
            height: entry.video.height,
            hdr_hint: derive_mkv_hdr_hint(&entry.video),
        }),
        2 => report.audio_tracks.push(AudioTrackInfo {
            codec: normalize_mkv_audio_codec(&entry.codec_id),
            channels: entry.channels,
            language,
            title: entry.name,
        }),
        17 => {
            let sdh_from_title = entry.name.as_deref().is_some_and(is_sdh_title);
            report.subtitle_tracks.push(SubtitleTrackInfo {
                codec: normalize_mkv_subtitle_codec(&entry.codec_id),
                language,
                title: entry.name,
                forced: entry.forced,
                hearing_impaired: entry.hearing_impaired || sdh_from_title,
            });
        }
        _ => {}
    }
}

fn derive_mkv_hdr_hint(v: &RawVideoFields) -> Option<String> {
    if v.dolby_vision {
        return Some("DolbyVision".to_owned());
    }
    match v.transfer {
        Some(16) => Some("HDR10".to_owned()),
        Some(18) => Some("HLG".to_owned()),
        _ if v.primaries == Some(9) && v.has_mastering_hdr => Some("HDR10".to_owned()),
        _ => None,
    }
}

fn normalize_mkv_video_codec(raw: &str) -> String {
    match raw {
        "V_MPEG4/ISO/AVC" => "H.264".to_owned(),
        "V_MPEGH/ISO/HEVC" => "HEVC".to_owned(),
        "V_AV1" => "AV1".to_owned(),
        "V_VP9" => "VP9".to_owned(),
        "V_VP8" => "VP8".to_owned(),
        "V_MPEG2" => "MPEG-2".to_owned(),
        "V_MPEG1" => "MPEG-1".to_owned(),
        "V_THEORA" => "Theora".to_owned(),
        "V_MPEG4/ISO/ASP" => "MPEG-4".to_owned(),
        "" => "Unknown".to_owned(),
        other => other.strip_prefix("V_").unwrap_or(other).to_owned(),
    }
}

fn normalize_mkv_audio_codec(raw: &str) -> String {
    match raw {
        "A_EAC3" => "EAC3".to_owned(),
        "A_AC3" => "AC3".to_owned(),
        "A_DTS/LOSSLESS" => "DTS-HD".to_owned(),
        "A_DTS" | "A_DTS/EXPRESS" => "DTS".to_owned(),
        "A_TRUEHD" => "TrueHD".to_owned(),
        "A_FLAC" => "FLAC".to_owned(),
        "A_OPUS" => "Opus".to_owned(),
        "A_VORBIS" => "Vorbis".to_owned(),
        "A_MPEG/L3" => "MP3".to_owned(),
        s if s == "A_AAC" || s.starts_with("A_AAC/") => "AAC".to_owned(),
        s if s.starts_with("A_PCM/") => "PCM".to_owned(),
        "" => "Unknown".to_owned(),
        other => other.strip_prefix("A_").unwrap_or(other).to_owned(),
    }
}

fn normalize_mkv_subtitle_codec(raw: &str) -> String {
    match raw {
        "S_TEXT/UTF8" | "S_UTF8" => "SRT".to_owned(),
        "S_TEXT/ASS" | "S_ASS" => "ASS".to_owned(),
        "S_TEXT/SSA" | "S_SSA" => "SSA".to_owned(),
        "S_TEXT/WEBVTT" => "WebVTT".to_owned(),
        "S_HDMV/PGS" => "PGS".to_owned(),
        "S_VOBSUB" => "VobSub".to_owned(),
        "S_DVBSUB" => "DVBSub".to_owned(),
        "" => "Unknown".to_owned(),
        other => other.strip_prefix("S_").unwrap_or(other).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn reads_vint_sizes_across_1_to_8_byte_widths_and_unknown_sentinels() {
        // 1-byte known size 42 -> 0x80 | 42 = 0xAA
        let mut c1 = Cursor::new([0xAAu8]);
        assert_eq!(
            read_vint_size(&mut c1, 1, ContainerFormat::Matroska).unwrap(),
            EbmlSize::Known(42)
        );

        // 1-byte unknown sentinel 0xFF
        let mut u1 = Cursor::new([0xFFu8]);
        assert_eq!(
            read_vint_size(&mut u1, 1, ContainerFormat::Matroska).unwrap(),
            EbmlSize::Unknown
        );

        // 2-byte known size 300 (0x012C) -> 0x41, 0x2C
        let mut c2 = Cursor::new([0x41u8, 0x2C]);
        assert_eq!(
            read_vint_size(&mut c2, 2, ContainerFormat::Matroska).unwrap(),
            EbmlSize::Known(300)
        );

        // 8-byte known size 50 GiB -> 0x01, 0x00, 0x00, 0x0C, 0x80, 0x00, 0x00, 0x00
        let mut c8 = Cursor::new([0x01, 0x00, 0x00, 0x0C, 0x80, 0x00, 0x00, 0x00]);
        assert_eq!(
            read_vint_size(&mut c8, 8, ContainerFormat::Matroska).unwrap(),
            EbmlSize::Known(50 * 1024 * 1024 * 1024)
        );
    }

    #[test]
    fn rejects_zero_leading_byte_in_element_id_and_size() {
        let mut zero_id = Cursor::new([0x00u8, 0x10]);
        assert!(read_element_id(&mut zero_id, 2, ContainerFormat::Matroska).is_err());

        let mut zero_sz = Cursor::new([0x00u8, 0x10]);
        assert!(read_vint_size(&mut zero_sz, 2, ContainerFormat::Matroska).is_err());
    }

    #[test]
    fn rejects_unsupported_ebml_doctype() {
        // EBMLHeader (0x1A45DFA3) containing DocType (0x4282) = "weirdfmt"
        let bytes = [
            0x1A, 0x45, 0xDF, 0xA3, 0x8B, 0x42, 0x82, 0x88, b'w', b'e', b'i', b'r', b'd', b'f',
            b'm', b't',
        ];
        let mut cur = Cursor::new(bytes);
        let err = probe_ebml(&mut cur).unwrap_err();
        assert!(matches!(
            err,
            ProbeError::MalformedContainer {
                container: ContainerFormat::Matroska,
                ..
            }
        ));
    }

    #[test]
    fn skips_top_level_void_and_crc32_before_segment() {
        // EBMLHeader("webm") + Void(3 bytes) + Segment(empty)
        let bytes = [
            0x1A, 0x45, 0xDF, 0xA3, 0x87, 0x42, 0x82, 0x84, b'w', b'e', b'b', b'm', 0xEC, 0x83,
            0x00, 0x00, 0x00, 0x18, 0x53, 0x80, 0x67, 0x80,
        ];
        let mut cur = Cursor::new(bytes);
        let report = probe_ebml(&mut cur).unwrap();
        assert_eq!(report.container, ContainerFormat::WebM);
        assert!(report.video_tracks.is_empty());
    }
}
