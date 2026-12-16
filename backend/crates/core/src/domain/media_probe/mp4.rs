//! Pure-Rust ISO-BMFF (`.mp4`, `.m4v`, `.mov`) box & track header parser.
//!
//! Supports 32-bit (`size32`) and 64-bit (`largesize64`) boxes, `Seek`-skipping
//! multi-gigabyte `mdat` payloads and unindexed sample tables (`stsz`, `co64`,
//! `stts`) so 40 GiB+ `.mp4` files probe in `< 1 ms` regardless of whether
//! `moov` appears before or after `mdat`.

use std::io::{Read, Seek, SeekFrom};

use super::{
    is_forced_title, is_sdh_title, normalize_raw_lang, AudioTrackInfo, ContainerFormat,
    MediaProbeReport, ProbeError, SubtitleTrackInfo, VideoTrackInfo,
};

const MAX_TOP_BOXES: usize = 512;
const MAX_CHILD_BOXES: usize = 256;
const MAX_TRAKS: usize = 128;
const MAX_SAMPLE_ENTRY_BYTES: u64 = 16 * 1024;
const MAX_NAME_BYTES: u64 = 1024;

pub(crate) const TOP_LEVEL_FOURCCS: &[[u8; 4]] = &[
    *b"ftyp", *b"styp", *b"moov", *b"mdat", *b"free", *b"skip", *b"wide", *b"pdin", *b"uuid",
    *b"meta", *b"sidx",
];

#[derive(Debug, Clone, Copy)]
struct BoxHeader {
    fourcc: [u8; 4],
    payload_start: u64,
    box_end: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandlerKind {
    Video,
    Audio,
    Subtitle { closed_caption: bool },
    Other,
}

#[derive(Default)]
struct RawStsdSample {
    fourcc: [u8; 4],
    width: u32,
    height: u32,
    hdr_hint: Option<String>,
    channels: Option<u32>,
    tx3g_forced: bool,
}

#[derive(Default)]
struct RawMdia {
    language: Option<String>,
    handler: Option<HandlerKind>,
    sample: Option<RawStsdSample>,
}

#[derive(Default)]
struct RawTrak {
    tkhd_width: u32,
    tkhd_height: u32,
    title: Option<String>,
    mdia: RawMdia,
}

/// Probes an ISO-BMFF (`.mp4`, `.m4v`, `.mov`) stream via `Read + Seek`.
pub fn probe_mp4<R: Read + Seek>(reader: &mut R) -> Result<MediaProbeReport, ProbeError> {
    let file_len = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(0))?;
    if file_len < 8 {
        return Err(malformed_mp4(
            "file shorter than 8-byte ISO-BMFF box header",
        ));
    }

    let mut report = MediaProbeReport {
        container: ContainerFormat::Mp4,
        ..MediaProbeReport::default()
    };

    for idx in 0..MAX_TOP_BOXES {
        let Some(hdr) = read_box_header(reader, file_len, idx > 0)? else {
            break;
        };
        if idx == 0 && !TOP_LEVEL_FOURCCS.contains(&hdr.fourcc) {
            return Err(malformed_mp4("unrecognized leading ISO-BMFF box type"));
        }
        if &hdr.fourcc == b"moov" {
            parse_moov(reader, hdr.box_end, &mut report)?;
            return Ok(report);
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(report)
}

fn malformed_mp4(reason: impl Into<String>) -> ProbeError {
    ProbeError::MalformedContainer {
        container: ContainerFormat::Mp4,
        reason: reason.into(),
    }
}

fn read_box_header<R: Read + Seek>(
    reader: &mut R,
    parent_end: u64,
    allow_zero_terminator: bool,
) -> Result<Option<BoxHeader>, ProbeError> {
    let box_start = reader.stream_position()?;
    if box_start >= parent_end {
        return Ok(None);
    }
    let rem = parent_end - box_start;
    if rem == 4 && allow_zero_terminator {
        let mut pad = [0u8; 4];
        reader.read_exact(&mut pad)?;
        if pad == [0, 0, 0, 0] {
            return Ok(None);
        }
        return Err(malformed_mp4("truncated 4-byte ISO-BMFF child box"));
    }
    if rem < 8 {
        return Err(malformed_mp4("truncated ISO-BMFF box header"));
    }

    let mut raw = [0u8; 8];
    reader.read_exact(&mut raw)?;
    let size32 = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let fourcc = [raw[4], raw[5], raw[6], raw[7]];
    if allow_zero_terminator && size32 == 0 && fourcc == [0, 0, 0, 0] {
        return Ok(None);
    }
    decode_box_bounds(reader, box_start, parent_end, size32, fourcc)
}

fn decode_box_bounds<R: Read + Seek>(
    reader: &mut R,
    box_start: u64,
    parent_end: u64,
    size32: u32,
    fourcc: [u8; 4],
) -> Result<Option<BoxHeader>, ProbeError> {
    let rem = parent_end - box_start;
    let (mut header_len, box_size) = match size32 {
        0 => (8u64, rem),
        1 => {
            if rem < 16 {
                return Err(malformed_mp4("truncated 64-bit largesize box header"));
            }
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext)?;
            let sz64 = u64::from_be_bytes(ext);
            if sz64 < 16 {
                return Err(malformed_mp4("invalid largesize64 < 16"));
            }
            (16u64, sz64)
        }
        2..=7 => return Err(malformed_mp4("invalid ISO-BMFF box size < 8")),
        n => (8u64, u64::from(n)),
    };

    if &fourcc == b"uuid" {
        header_len += 16;
        if box_size < header_len || rem < header_len {
            return Err(malformed_mp4("truncated uuid extended box header"));
        }
        reader.seek(SeekFrom::Current(16))?;
    }

    let box_end = box_start
        .checked_add(box_size)
        .ok_or_else(|| malformed_mp4("ISO-BMFF box size overflow"))?;
    if box_end > parent_end {
        return Err(malformed_mp4("ISO-BMFF box extends past parent boundary"));
    }
    Ok(Some(BoxHeader {
        fourcc,
        payload_start: box_start + header_len,
        box_end,
    }))
}

fn parse_moov<R: Read + Seek>(
    reader: &mut R,
    moov_end: u64,
    report: &mut MediaProbeReport,
) -> Result<(), ProbeError> {
    let mut trak_count = 0usize;
    for _ in 0..MAX_CHILD_BOXES {
        let Some(hdr) = read_box_header(reader, moov_end, true)? else {
            break;
        };
        if &hdr.fourcc == b"trak" && trak_count < MAX_TRAKS {
            let trak = parse_trak(reader, hdr.box_end)?;
            push_trak(trak, report);
            trak_count += 1;
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(())
}

fn parse_trak<R: Read + Seek>(reader: &mut R, trak_end: u64) -> Result<RawTrak, ProbeError> {
    let mut trak = RawTrak::default();
    for _ in 0..MAX_CHILD_BOXES {
        let Some(hdr) = read_box_header(reader, trak_end, true)? else {
            break;
        };
        let payload_len = hdr.box_end - hdr.payload_start;
        match &hdr.fourcc {
            b"tkhd" => parse_tkhd(reader, payload_len, &mut trak)?,
            b"udta" => trak.title = parse_udta_name(reader, hdr.box_end)?,
            b"mdia" => parse_mdia(reader, hdr.box_end, &mut trak.mdia)?,
            _ => {}
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(trak)
}

fn parse_tkhd<R: Read>(
    reader: &mut R,
    payload_len: u64,
    trak: &mut RawTrak,
) -> Result<(), ProbeError> {
    if !(84..=256).contains(&payload_len) {
        return Ok(());
    }
    let n = usize::try_from(payload_len).unwrap_or(0);
    let mut buf = vec![0u8; n];
    reader.read_exact(&mut buf)?;
    let version = buf.first().copied().unwrap_or(0);
    let wh_offset = if version == 1 { 88usize } else { 76usize };
    if let (Some(wb), Some(hb)) = (
        buf.get(wh_offset..wh_offset + 4),
        buf.get(wh_offset + 4..wh_offset + 8),
    ) {
        trak.tkhd_width = read_be_u32(wb) >> 16;
        trak.tkhd_height = read_be_u32(hb) >> 16;
    }
    Ok(())
}

fn parse_udta_name<R: Read + Seek>(
    reader: &mut R,
    udta_end: u64,
) -> Result<Option<String>, ProbeError> {
    for _ in 0..32 {
        let Some(hdr) = read_box_header(reader, udta_end, true)? else {
            break;
        };
        let len = hdr.box_end - hdr.payload_start;
        if &hdr.fourcc == b"name" && len > 0 && len <= MAX_NAME_BYTES {
            let n = usize::try_from(len).unwrap_or(0);
            let mut buf = vec![0u8; n];
            reader.read_exact(&mut buf)?;
            let text = String::from_utf8_lossy(&buf)
                .trim_matches('\0')
                .trim()
                .to_owned();
            if !text.is_empty() {
                return Ok(Some(text));
            }
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(None)
}

fn parse_mdia<R: Read + Seek>(
    reader: &mut R,
    mdia_end: u64,
    mdia: &mut RawMdia,
) -> Result<(), ProbeError> {
    for _ in 0..MAX_CHILD_BOXES {
        let Some(hdr) = read_box_header(reader, mdia_end, true)? else {
            break;
        };
        let len = hdr.box_end - hdr.payload_start;
        match &hdr.fourcc {
            b"mdhd" => mdia.language = parse_mdhd_language(reader, len)?,
            b"hdlr" => mdia.handler = parse_hdlr(reader, len)?,
            b"minf" => mdia.sample = parse_minf_for_stsd(reader, hdr.box_end)?,
            _ => {}
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(())
}

fn parse_mdhd_language<R: Read>(reader: &mut R, len: u64) -> Result<Option<String>, ProbeError> {
    if len < 22 {
        return Ok(None);
    }
    let read_n = usize::try_from(len.min(64)).unwrap_or(0);
    let mut buf = vec![0u8; read_n];
    reader.read_exact(&mut buf)?;
    let version = buf.first().copied().unwrap_or(0);
    let lang_offset = match version {
        0 => 20usize,
        1 => 32usize,
        _ => return Ok(None),
    };
    let Some(pair) = buf.get(lang_offset..lang_offset + 2) else {
        return Ok(None);
    };
    let packed = u16::from_be_bytes([pair[0], pair[1]]);
    Ok(decode_mdhd_language(packed))
}

/// Unpacks a 15-bit ISO-639-2/T language integer from `mdhd` into 3 ASCII lowercase bytes
/// (e.g. `0x5925 -> b"vie"`, `0x15C7 -> b"eng"`, `0x55C4 -> b"und"`).
pub(crate) fn unpack_iso639_2t(packed: u16) -> Option<[u8; 3]> {
    let c1 = ((packed >> 10) & 0x1F) as u8;
    let c2 = ((packed >> 5) & 0x1F) as u8;
    let c3 = (packed & 0x1F) as u8;
    if (1..=26).contains(&c1) && (1..=26).contains(&c2) && (1..=26).contains(&c3) {
        Some([c1 + 0x60, c2 + 0x60, c3 + 0x60])
    } else {
        None
    }
}

fn decode_mdhd_language(packed: u16) -> Option<String> {
    let chars = unpack_iso639_2t(packed)?;
    let raw = std::str::from_utf8(&chars).ok()?;
    normalize_raw_lang(raw)
}

fn parse_hdlr<R: Read>(reader: &mut R, len: u64) -> Result<Option<HandlerKind>, ProbeError> {
    if len < 12 {
        return Ok(None);
    }
    let mut buf = [0u8; 12];
    reader.read_exact(&mut buf)?;
    let kind = match &buf[8..12] {
        b"vide" => HandlerKind::Video,
        b"soun" => HandlerKind::Audio,
        b"clcp" => HandlerKind::Subtitle {
            closed_caption: true,
        },
        b"sbtl" | b"subp" | b"text" => HandlerKind::Subtitle {
            closed_caption: false,
        },
        _ => HandlerKind::Other,
    };
    Ok(Some(kind))
}

fn parse_minf_for_stsd<R: Read + Seek>(
    reader: &mut R,
    minf_end: u64,
) -> Result<Option<RawStsdSample>, ProbeError> {
    for _ in 0..32 {
        let Some(hdr) = read_box_header(reader, minf_end, true)? else {
            break;
        };
        if &hdr.fourcc == b"stbl" {
            return parse_stbl_for_stsd(reader, hdr.box_end);
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(None)
}

fn parse_stbl_for_stsd<R: Read + Seek>(
    reader: &mut R,
    stbl_end: u64,
) -> Result<Option<RawStsdSample>, ProbeError> {
    for _ in 0..32 {
        let Some(hdr) = read_box_header(reader, stbl_end, true)? else {
            break;
        };
        if &hdr.fourcc == b"stsd" {
            return parse_stsd(reader, hdr.box_end);
        }
        reader.seek(SeekFrom::Start(hdr.box_end))?;
    }
    Ok(None)
}

fn parse_stsd<R: Read + Seek>(
    reader: &mut R,
    stsd_end: u64,
) -> Result<Option<RawStsdSample>, ProbeError> {
    let pos = reader.stream_position()?;
    if stsd_end.saturating_sub(pos) < 16 {
        return Ok(None);
    }
    let mut full_hdr = [0u8; 8];
    reader.read_exact(&mut full_hdr)?;
    let entry_count = u32::from_be_bytes([full_hdr[4], full_hdr[5], full_hdr[6], full_hdr[7]]);
    if entry_count == 0 {
        return Ok(None);
    }
    let Some(entry_hdr) = read_box_header(reader, stsd_end, false)? else {
        return Ok(None);
    };
    let payload_len = (entry_hdr.box_end - entry_hdr.payload_start).min(MAX_SAMPLE_ENTRY_BYTES);
    let n = usize::try_from(payload_len).unwrap_or(0);
    let mut payload = vec![0u8; n];
    reader.read_exact(&mut payload)?;
    Ok(Some(decode_sample_entry(entry_hdr.fourcc, &payload)))
}

fn decode_sample_entry(fourcc: [u8; 4], payload: &[u8]) -> RawStsdSample {
    let mut sample = RawStsdSample {
        fourcc,
        ..RawStsdSample::default()
    };
    if let (Some(wb), Some(hb)) = (payload.get(24..26), payload.get(26..28)) {
        sample.width = u32::from(u16::from_be_bytes([wb[0], wb[1]]));
        sample.height = u32::from(u16::from_be_bytes([hb[0], hb[1]]));
    }
    sample.hdr_hint = inspect_visual_hdr(fourcc, payload.get(78..).unwrap_or(&[]));
    sample.channels = extract_audio_channels(payload);
    if &fourcc == b"tx3g" {
        if let Some(flags_raw) = payload.get(8..12) {
            sample.tx3g_forced = (read_be_u32(flags_raw) & 0x8000_0000) != 0;
        }
    }
    sample
}

fn inspect_visual_hdr(fourcc: [u8; 4], ext_boxes: &[u8]) -> Option<String> {
    let mut is_dv = matches!(&fourcc, b"dvh1" | b"dvhe" | b"dav1" | b"dvav");
    let mut transfer: Option<u16> = None;
    let mut has_hdr_meta = false;

    let mut offset = 0usize;
    while let Some(hdr) = ext_boxes.get(offset..offset + 8) {
        let sz = usize::try_from(read_be_u32(&hdr[0..4])).unwrap_or(0);
        if sz < 8 {
            break;
        }
        let Some(box_slice) = ext_boxes.get(offset..offset.saturating_add(sz)) else {
            break;
        };
        match &hdr[4..8] {
            b"dvcC" | b"dvvC" | b"dvwC" => is_dv = true,
            b"mdcv" | b"clli" => has_hdr_meta = true,
            b"colr" => {
                if let (Some(kind), Some(tr)) = (box_slice.get(8..12), box_slice.get(14..16)) {
                    if kind == b"nclx" || kind == b"nclc" {
                        transfer = Some(u16::from_be_bytes([tr[0], tr[1]]));
                    }
                }
            }
            _ => {}
        }
        offset = offset.saturating_add(sz);
    }

    if is_dv {
        Some("DolbyVision".to_owned())
    } else if transfer == Some(16) || has_hdr_meta {
        Some("HDR10".to_owned())
    } else if transfer == Some(18) {
        Some("HLG".to_owned())
    } else {
        None
    }
}

fn extract_audio_channels(payload: &[u8]) -> Option<u32> {
    let qt_ver = payload
        .get(8..10)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .unwrap_or(0);
    let ch = if qt_ver == 2 {
        payload.get(32..36).map(read_be_u32).unwrap_or(0)
    } else {
        payload
            .get(16..18)
            .map(|b| u32::from(u16::from_be_bytes([b[0], b[1]])))
            .unwrap_or(0)
    };
    if ch > 0 && ch <= 64 {
        Some(ch)
    } else {
        None
    }
}

fn push_trak(trak: RawTrak, report: &mut MediaProbeReport) {
    let Some(handler) = trak.mdia.handler else {
        return;
    };
    let Some(sample) = trak.mdia.sample else {
        return;
    };
    match handler {
        HandlerKind::Video => {
            let width = if sample.width > 0 {
                sample.width
            } else {
                trak.tkhd_width
            };
            let height = if sample.height > 0 {
                sample.height
            } else {
                trak.tkhd_height
            };
            report.video_tracks.push(VideoTrackInfo {
                codec: normalize_mp4_video_codec(sample.fourcc),
                width,
                height,
                hdr_hint: sample.hdr_hint,
            });
        }
        HandlerKind::Audio => report.audio_tracks.push(AudioTrackInfo {
            codec: normalize_mp4_audio_codec(sample.fourcc),
            channels: sample.channels,
            language: trak.mdia.language,
            title: trak.title,
        }),
        HandlerKind::Subtitle { closed_caption } => {
            let sdh_title = trak.title.as_deref().is_some_and(is_sdh_title);
            let forced_title = trak.title.as_deref().is_some_and(is_forced_title);
            report.subtitle_tracks.push(SubtitleTrackInfo {
                codec: normalize_mp4_subtitle_codec(sample.fourcc),
                language: trak.mdia.language,
                title: trak.title,
                forced: sample.tx3g_forced || forced_title,
                hearing_impaired: closed_caption || sdh_title,
            });
        }
        HandlerKind::Other => {}
    }
}

fn normalize_mp4_video_codec(fourcc: [u8; 4]) -> String {
    match &fourcc {
        b"avc1" | b"avc3" => "H.264".to_owned(),
        b"hvc1" | b"hev1" => "HEVC".to_owned(),
        b"dvh1" | b"dvhe" | b"dav1" | b"dvav" => "DolbyVision".to_owned(),
        b"av01" => "AV1".to_owned(),
        b"vp09" => "VP9".to_owned(),
        b"vp08" => "VP8".to_owned(),
        b"mp4v" => "MPEG-4".to_owned(),
        _ => fourcc_to_label(fourcc),
    }
}

fn normalize_mp4_audio_codec(fourcc: [u8; 4]) -> String {
    match &fourcc {
        b"mp4a" => "AAC".to_owned(),
        b"ac-3" => "AC3".to_owned(),
        b"ec-3" => "EAC3".to_owned(),
        b"Opus" | b"opus" => "Opus".to_owned(),
        b"fLaC" | b"flac" => "FLAC".to_owned(),
        b"mlpa" => "TrueHD".to_owned(),
        b"dtsh" | b"dtsl" => "DTS-HD".to_owned(),
        b"dtsc" | b"dtse" => "DTS".to_owned(),
        b"alac" => "ALAC".to_owned(),
        b".mp3" => "MP3".to_owned(),
        _ => fourcc_to_label(fourcc),
    }
}

fn normalize_mp4_subtitle_codec(fourcc: [u8; 4]) -> String {
    match &fourcc {
        b"tx3g" | b"text" => "tx3g".to_owned(),
        b"wvtt" => "wvtt".to_owned(),
        b"stpp" => "stpp".to_owned(),
        b"c608" => "CEA-608".to_owned(),
        b"c708" => "CEA-708".to_owned(),
        b"mp4s" => "VobSub".to_owned(),
        _ => fourcc_to_label(fourcc),
    }
}

fn fourcc_to_label(fourcc: [u8; 4]) -> String {
    let text = String::from_utf8_lossy(&fourcc);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "Unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn read_be_u32(slice: &[u8]) -> u32 {
    match slice {
        [a, b, c, d, ..] => u32::from_be_bytes([*a, *b, *c, *d]),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn make_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let sz = (8 + payload.len()) as u32;
        let mut v = sz.to_be_bytes().to_vec();
        v.extend_from_slice(fourcc);
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn skips_uuid_extended_top_level_box_and_size_zero_eof_moov() {
        let mut stream = make_box(b"ftyp", b"isom\x00\x00\x00\x00isom");
        // Top-level uuid box: 8-byte header + 16-byte UUID + 4-byte payload = 28 bytes
        let mut uuid_box = 28u32.to_be_bytes().to_vec();
        uuid_box.extend_from_slice(b"uuid");
        uuid_box.extend_from_slice(&[0xAB; 16]);
        uuid_box.extend_from_slice(&[0xCD; 4]);
        stream.extend_from_slice(&uuid_box);

        // Trailing moov with size32 == 0 (extends to EOF)
        stream.extend_from_slice(&0u32.to_be_bytes());
        stream.extend_from_slice(b"moov");
        stream.extend_from_slice(&make_box(b"mvhd", &[0u8; 32]));

        let mut cur = Cursor::new(stream);
        let report = probe_mp4(&mut cur).unwrap();
        assert_eq!(report.container, ContainerFormat::Mp4);
    }

    #[test]
    fn falls_back_to_tkhd_dimensions_and_handles_udta_zero_terminator() {
        // tkhd v0: 84-byte payload with 16.16 fixed-point 1920x1080 at offsets 76..84
        let mut tkhd_payload = vec![0u8; 84];
        tkhd_payload[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        tkhd_payload[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
        let tkhd = make_box(b"tkhd", &tkhd_payload);

        // udta with name atom + 4-byte QuickTime 0x0000_0000 terminator
        let mut udta_body = make_box(b"name", b"Director Cut");
        udta_body.extend_from_slice(&[0, 0, 0, 0]);
        let udta = make_box(b"udta", &udta_body);

        // VisualSampleEntry with 0x0 coded dims so tkhd fallback kicks in
        let visual = make_box(b"avc1", &[0u8; 78]);
        let mut stsd_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd_body.extend_from_slice(&visual);
        let stbl = make_box(b"stbl", &make_box(b"stsd", &stsd_body));
        let minf = make_box(b"minf", &stbl);
        let mut hdlr_p = vec![0u8; 25];
        hdlr_p[8..12].copy_from_slice(b"vide");
        let mut mdia_body = make_box(b"hdlr", &hdlr_p);
        mdia_body.extend_from_slice(&minf);

        let mut trak_body = tkhd;
        trak_body.extend_from_slice(&udta);
        trak_body.extend_from_slice(&make_box(b"mdia", &mdia_body));
        let moov = make_box(b"moov", &make_box(b"trak", &trak_body));

        let mut cur = Cursor::new(moov);
        let report = probe_mp4(&mut cur).unwrap();
        assert_eq!(report.video_tracks.len(), 1);
        assert_eq!(report.video_tracks[0].width, 1920);
        assert_eq!(report.video_tracks[0].height, 1080);
    }

    #[test]
    fn parses_quicktime_v2_audio_sample_entry_channels() {
        let mut audio_p = vec![0u8; 40];
        audio_p[8..10].copy_from_slice(&2u16.to_be_bytes()); // QuickTime AudioSampleEntry v2
        audio_p[32..36].copy_from_slice(&8u32.to_be_bytes()); // 7.1 (8 channels)
        let entry = make_box(b"mlpa", &audio_p);

        let mut stsd_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd_body.extend_from_slice(&entry);
        let minf = make_box(b"minf", &make_box(b"stbl", &make_box(b"stsd", &stsd_body)));
        let mut hdlr_p = vec![0u8; 25];
        hdlr_p[8..12].copy_from_slice(b"soun");
        let mut mdia_body = make_box(b"hdlr", &hdlr_p);
        mdia_body.extend_from_slice(&minf);

        let moov = make_box(b"moov", &make_box(b"trak", &make_box(b"mdia", &mdia_body)));
        let mut cur = Cursor::new(moov);
        let report = probe_mp4(&mut cur).unwrap();
        assert_eq!(report.audio_tracks.len(), 1);
        assert_eq!(report.audio_tracks[0].codec, "TrueHD");
        assert_eq!(report.audio_tracks[0].channels, Some(8));
    }

    #[test]
    fn rejects_invalid_small_box_size_between_2_and_7() {
        let mut bad = 5u32.to_be_bytes().to_vec();
        bad.extend_from_slice(b"ftyp0000");
        let mut cur = Cursor::new(bad);
        assert!(matches!(
            probe_mp4(&mut cur),
            Err(ProbeError::MalformedContainer {
                container: ContainerFormat::Mp4,
                ..
            })
        ));
    }
}
