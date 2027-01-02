//! Pure, bounded HLS (`.m3u8`) playlist parser (RFC 8216 subset).
//!
//! Supports master playlist variant selection (highest bandwidth + matching
//! default audio rendition), media segments, `#EXT-X-MAP`, `#EXT-X-KEY`
//! (`NONE` / `AES-128`), `#EXT-X-BYTERANGE`, `#EXT-X-DISCONTINUITY`, and
//! rejects DRM (`SAMPLE-AES`, etc.), live streams without `#EXT-X-ENDLIST`,
//! and non-HTTP(S) URIs.

use reqwest::Url;

use crate::retry::Failure;

/// Maximum segments accepted from one media playlist.
pub const MAX_SEGMENTS: usize = 50_000;

/// Parsed HLS playlist.
#[derive(Debug, Clone, PartialEq)]
pub enum Playlist {
    Master(MasterPlaylist),
    Media(MediaPlaylist),
}

/// A master playlist with video variants and optional separate audio groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterPlaylist {
    pub variants: Vec<Variant>,
    pub audio_renditions: Vec<AudioRendition>,
}

/// One `#EXT-X-STREAM-INF` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub uri: String,
    pub bandwidth: u64,
    pub resolution: Option<String>,
    pub audio_group: Option<String>,
}

/// One `#EXT-X-MEDIA:TYPE=AUDIO` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioRendition {
    pub group_id: String,
    pub uri: String,
    pub is_default: bool,
    pub language: Option<String>,
}

/// A byte range (`length@offset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

/// Encryption key info (`AES-128` only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsKey {
    pub uri: String,
    pub iv: Option<String>,
}

/// Initialization segment info (`#EXT-X-MAP`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HlsMap {
    pub uri: String,
    pub byte_range: Option<ByteRange>,
}

/// One downloadable media segment.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub index: usize,
    pub sequence: u64,
    pub uri: String,
    pub duration: f64,
    pub discontinuity: bool,
    pub byte_range: Option<ByteRange>,
    pub map_index: Option<usize>,
    pub key_index: Option<usize>,
}

/// Parsed VOD media playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlaylist {
    pub target_duration: u64,
    pub media_sequence: u64,
    pub maps: Vec<HlsMap>,
    pub keys: Vec<HlsKey>,
    pub segments: Vec<Segment>,
}

impl MasterPlaylist {
    /// Selects the highest-bandwidth variant and matching default audio URI (if separate).
    pub fn pick_best(&self) -> Option<(&Variant, Option<&AudioRendition>)> {
        let variant = self.variants.iter().max_by_key(|v| v.bandwidth)?;
        let audio = variant.audio_group.as_deref().and_then(|group| {
            self.audio_renditions
                .iter()
                .filter(|a| a.group_id == group)
                .max_by_key(|a| usize::from(a.is_default))
        });
        Some((variant, audio))
    }
}

/// Parses an M3U8 playlist resolved against `base_url`.
pub fn parse(body: &str, base_url: &Url) -> Result<Playlist, Failure> {
    let trimmed = body.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with("#EXTM3U") {
        return Err(Failure::BadContent {
            reason: "HLS playlist is missing the #EXTM3U header.".to_owned(),
        });
    }
    if trimmed.contains("#EXT-X-STREAM-INF:") {
        return parse_master(trimmed, base_url).map(Playlist::Master);
    }
    parse_media(trimmed, base_url).map(Playlist::Media)
}

fn parse_master(text: &str, base_url: &Url) -> Result<MasterPlaylist, Failure> {
    let mut variants = Vec::new();
    let mut audio_renditions = Vec::new();
    let mut pending: Option<(u64, Option<String>, Option<String>)> = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            if let Some(audio) = parse_audio_media(rest, base_url)? {
                audio_renditions.push(audio);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let attrs = parse_attrs(rest);
            let bw = attr_val(&attrs, "BANDWIDTH")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let res = attr_val(&attrs, "RESOLUTION").map(str::to_owned);
            let audio = attr_val(&attrs, "AUDIO").map(str::to_owned);
            pending = Some((bw, res, audio));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some((bandwidth, resolution, audio_group)) = pending.take() {
            let uri = resolve_http_uri(base_url, line)?;
            variants.push(Variant {
                uri,
                bandwidth,
                resolution,
                audio_group,
            });
        }
    }
    if variants.is_empty() {
        return Err(Failure::BadContent {
            reason: "HLS master playlist contains no playable variants.".to_owned(),
        });
    }
    Ok(MasterPlaylist {
        variants,
        audio_renditions,
    })
}

fn parse_audio_media(raw: &str, base_url: &Url) -> Result<Option<AudioRendition>, Failure> {
    let attrs = parse_attrs(raw);
    let kind = attr_val(&attrs, "TYPE").unwrap_or("");
    if !kind.eq_ignore_ascii_case("AUDIO") {
        return Ok(None);
    }
    let Some(group_id) = attr_val(&attrs, "GROUP-ID") else {
        return Ok(None);
    };
    let Some(raw_uri) = attr_val(&attrs, "URI") else {
        return Ok(None);
    };
    let is_default = attr_val(&attrs, "DEFAULT").is_some_and(|v| v.eq_ignore_ascii_case("YES"));
    let language = attr_val(&attrs, "LANGUAGE").map(str::to_owned);
    Ok(Some(AudioRendition {
        group_id: group_id.to_owned(),
        uri: resolve_http_uri(base_url, raw_uri)?,
        is_default,
        language,
    }))
}

#[derive(Default)]
struct MediaCursor {
    target_duration: u64,
    media_sequence: u64,
    saw_endlist: bool,
    pending_duration: Option<f64>,
    pending_discontinuity: bool,
    pending_byterange: Option<ByteRange>,
    last_range_end: u64,
    current_map: Option<usize>,
    current_key: Option<usize>,
    maps: Vec<HlsMap>,
    keys: Vec<HlsKey>,
    segments: Vec<Segment>,
}

fn parse_media(text: &str, base_url: &Url) -> Result<MediaPlaylist, Failure> {
    let mut cur = MediaCursor {
        target_duration: 6,
        ..MediaCursor::default()
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            handle_media_tag(&mut cur, line, base_url)?;
            continue;
        }
        if cur.segments.len() >= MAX_SEGMENTS {
            return Err(Failure::BadContent {
                reason: "HLS playlist exceeds maximum segment count.".to_owned(),
            });
        }
        let uri = resolve_http_uri(base_url, line)?;
        let index = cur.segments.len();
        cur.segments.push(Segment {
            index,
            sequence: cur.media_sequence.saturating_add(index as u64),
            uri,
            duration: cur.pending_duration.take().unwrap_or(cur.target_duration as f64),
            discontinuity: std::mem::take(&mut cur.pending_discontinuity),
            byte_range: cur.pending_byterange.take(),
            map_index: cur.current_map,
            key_index: cur.current_key,
        });
    }
    if !cur.saw_endlist {
        return Err(Failure::BadContent {
            reason: "Live HLS streams without #EXT-X-ENDLIST cannot be downloaded.".to_owned(),
        });
    }
    if cur.segments.is_empty() {
        return Err(Failure::BadContent {
            reason: "HLS media playlist contains no segments.".to_owned(),
        });
    }
    Ok(MediaPlaylist {
        target_duration: cur.target_duration,
        media_sequence: cur.media_sequence,
        maps: cur.maps,
        keys: cur.keys,
        segments: cur.segments,
    })
}

fn handle_media_tag(cur: &mut MediaCursor, line: &str, base_url: &Url) -> Result<(), Failure> {
    if line == "#EXT-X-ENDLIST" {
        cur.saw_endlist = true;
    } else if line == "#EXT-X-DISCONTINUITY" {
        cur.pending_discontinuity = true;
    } else if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
        cur.target_duration = rest.trim().parse::<u64>().unwrap_or(6).max(1);
    } else if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
        cur.media_sequence = rest.trim().parse::<u64>().unwrap_or(0);
    } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
        let dur_str = rest.split(',').next().unwrap_or("").trim();
        cur.pending_duration = dur_str.parse::<f64>().ok().filter(|d| *d >= 0.0);
    } else if let Some(rest) = line.strip_prefix("#EXT-X-BYTERANGE:") {
        let br = parse_byterange(rest.trim(), cur.last_range_end)?;
        cur.last_range_end = br.end.saturating_add(1);
        cur.pending_byterange = Some(br);
    } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
        let attrs = parse_attrs(rest);
        let raw_uri = attr_val(&attrs, "URI").ok_or_else(|| Failure::BadContent {
            reason: "HLS #EXT-X-MAP is missing URI.".to_owned(),
        })?;
        let byte_range = attr_val(&attrs, "BYTERANGE")
            .map(|v| parse_byterange(v, 0))
            .transpose()?;
        let idx = cur.maps.len();
        cur.maps.push(HlsMap {
            uri: resolve_http_uri(base_url, raw_uri)?,
            byte_range,
        });
        cur.current_map = Some(idx);
    } else if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
        handle_key_tag(cur, rest, base_url)?;
    }
    Ok(())
}

fn handle_key_tag(cur: &mut MediaCursor, rest: &str, base_url: &Url) -> Result<(), Failure> {
    let attrs = parse_attrs(rest);
    let method = attr_val(&attrs, "METHOD").unwrap_or("NONE");
    if method.eq_ignore_ascii_case("NONE") {
        cur.current_key = None;
        return Ok(());
    }
    if !method.eq_ignore_ascii_case("AES-128") {
        return Err(Failure::BadContent {
            reason: format!("DRM-protected HLS streams ({method}) cannot be downloaded."),
        });
    }
    let raw_uri = attr_val(&attrs, "URI").ok_or_else(|| Failure::BadContent {
        reason: "HLS AES-128 #EXT-X-KEY is missing URI.".to_owned(),
    })?;
    let key = HlsKey {
        uri: resolve_http_uri(base_url, raw_uri)?,
        iv: attr_val(&attrs, "IV").map(str::to_owned),
    };
    if let Some(existing) = cur.keys.iter().position(|k| k == &key) {
        cur.current_key = Some(existing);
    } else {
        cur.keys.push(key);
        cur.current_key = Some(cur.keys.len() - 1);
    }
    Ok(())
}

fn parse_byterange(raw: &str, default_offset: u64) -> Result<ByteRange, Failure> {
    let (len_str, off_str) = match raw.split_once('@') {
        Some((l, o)) => (l.trim(), Some(o.trim())),
        None => (raw.trim(), None),
    };
    let len = len_str.parse::<u64>().map_err(|_| Failure::BadContent {
        reason: "Invalid HLS byte-range length.".to_owned(),
    })?;
    if len == 0 {
        return Err(Failure::BadContent {
            reason: "HLS byte-range length must be positive.".to_owned(),
        });
    }
    let start = match off_str {
        Some(s) => s.parse::<u64>().map_err(|_| Failure::BadContent {
            reason: "Invalid HLS byte-range offset.".to_owned(),
        })?,
        None => default_offset,
    };
    Ok(ByteRange {
        start,
        end: start.saturating_add(len - 1),
    })
}

fn resolve_http_uri(base_url: &Url, raw: &str) -> Result<String, Failure> {
    let joined = base_url.join(raw.trim()).map_err(|_| Failure::BadContent {
        reason: "HLS playlist contains a malformed URI.".to_owned(),
    })?;
    if !matches!(joined.scheme(), "http" | "https") {
        return Err(Failure::BadContent {
            reason: "HLS playlist references a non-HTTP URI.".to_owned(),
        });
    }
    if !joined.username().is_empty() || joined.password().is_some() {
        return Err(Failure::BadContent {
            reason: "HLS playlist URI carries embedded credentials.".to_owned(),
        });
    }
    Ok(joined.to_string())
}

fn parse_attrs(input: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = input.trim();
    while !rest.is_empty() {
        let Some((key, after_eq)) = rest.split_once('=') else {
            break;
        };
        let key = key.trim().trim_start_matches(',').trim().to_ascii_uppercase();
        let after_eq = after_eq.trim_start();
        let (val, next) = if let Some(quoted) = after_eq.strip_prefix('"') {
            match quoted.split_once('"') {
                Some((v, tail)) => (v.to_owned(), tail.trim_start_matches(',').trim_start()),
                None => (quoted.to_owned(), ""),
            }
        } else {
            match after_eq.split_once(',') {
                Some((v, tail)) => (v.trim().to_owned(), tail.trim_start()),
                None => (after_eq.trim().to_owned(), ""),
            }
        };
        if !key.is_empty() {
            out.push((key, val));
        }
        rest = next;
    }
    out
}

fn attr_val<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}
