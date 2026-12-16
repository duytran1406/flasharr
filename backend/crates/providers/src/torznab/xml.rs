//! Pure-Rust streaming/tag XML parser for Torznab, Newznab, RSS 2.0, and Atom 1.0 feeds.
//!
//! Handles XML comments, `<![CDATA[...]]>` sections, named and numeric XML
//! entities (`&amp;`, `&quot;`, `&lt;`, `&gt;`, `&apos;`, `&#...;`, `&#x...;`),
//! arbitrary attribute ordering and quote styles, `<torznab:attr>` /
//! `<newznab:attr>` key-value tags, `<enclosure>` tags, and Atom `<entry>` links
//! without external C or heavy XML dependencies.

use flasharr_core::domain::{
    locator::{Locator, SensitiveUrl, TorrentSource},
    CoreError, InfoHash,
};
use reqwest::Url;

/// Supported XML feed / indexer protocol dialects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeedFormat {
    /// Torznab XML API (`t=caps`, `t=search`, `t=movie`, `t=tvsearch`).
    #[default]
    Torznab,
    /// Newznab XML API (`t=caps`, `t=search`, `t=movie`, `t=tvsearch`).
    Newznab,
    /// Plain RSS 2.0 or Atom 1.0 syndication feed (single GET URL).
    Rss,
}

impl FeedFormat {
    /// Parses an optional settings value (`"torznab"`, `"newznab"`, `"rss"`).
    /// Empty or `None` defaults to [`Self::Torznab`].
    pub fn parse(raw: Option<&str>) -> Result<Self, CoreError> {
        let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Self::Torznab);
        };
        if trimmed.eq_ignore_ascii_case("torznab") {
            Ok(Self::Torznab)
        } else if trimmed.eq_ignore_ascii_case("newznab") {
            Ok(Self::Newznab)
        } else if trimmed.eq_ignore_ascii_case("rss") {
            Ok(Self::Rss)
        } else {
            Err(CoreError::invalid(
                "Torznab: unsupported format; expected torznab, newznab, or rss",
            ))
        }
    }

    /// Canonical lowercase setting identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Torznab => "torznab",
            Self::Newznab => "newznab",
            Self::Rss => "rss",
        }
    }

    /// True for Torznab and Newznab query-API endpoints (`?t=...`).
    pub fn supports_api_queries(self) -> bool {
        matches!(self, Self::Torznab | Self::Newznab)
    }
}

/// Parsed `<caps>` capability summary from a `t=caps` probe.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TorznabCaps {
    pub server_title: Option<String>,
    pub search_available: bool,
    pub tv_search_available: bool,
    pub movie_search_available: bool,
    pub tv_params: Vec<String>,
    pub movie_params: Vec<String>,
}

/// Structured `<error code="..."/>` reported in a Torznab/Newznab XML payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TorznabXmlError {
    pub code: Option<u32>,
}

impl TorznabXmlError {
    /// True when the error code indicates upstream rate limiting (`429` or Newznab `500`).
    pub fn is_rate_limited(self) -> bool {
        matches!(self.code, Some(429 | 500))
    }

    /// True when the error code indicates rejected credentials or account status (`100..=199`).
    pub fn is_auth(self) -> bool {
        matches!(self.code, Some(100..=199))
    }

    /// True when the indexer reports an unsupported search function or parameter (`200..=299`).
    pub fn is_unsupported_function(self) -> bool {
        matches!(self.code, Some(200..=299))
    }
}

/// One parsed release item from a Torznab, Newznab, RSS 2.0, or Atom feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssFeedItem {
    pub guid: String,
    pub title: String,
    pub locator: Locator,
    pub size_bytes: Option<u64>,
    pub seeders: Option<u32>,
    pub peers: Option<u32>,
    pub info_hash: Option<InfoHash>,
    pub published_at: Option<String>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<u32>,
    pub tmdb_id: Option<u32>,
    pub indexer_name: Option<String>,
}

/// Outcome of parsing a feed XML body before mapping errors into [`CoreError`].
#[derive(Debug)]
pub enum ParsedFeed {
    Items(Vec<RssFeedItem>),
    ProtocolError(TorznabXmlError),
}

/// Outcome of parsing a `t=caps` XML body.
#[derive(Debug)]
pub enum ParsedCaps {
    Caps(TorznabCaps),
    ProtocolError(TorznabXmlError),
}

#[derive(Debug, Default)]
struct ItemAttributes {
    seeders: Option<u32>,
    peers: Option<u32>,
    size: Option<u64>,
    info_hash: Option<InfoHash>,
    magnet_url: Option<String>,
    imdb_id: Option<String>,
    tvdb_id: Option<u32>,
    tmdb_id: Option<u32>,
}

#[derive(Debug, Default)]
struct RawEntry {
    guid: Option<String>,
    title: Option<String>,
    link_url: Option<String>,
    enclosure_url: Option<String>,
    enclosure_len: Option<u64>,
    enclosure_type: Option<String>,
    published_at: Option<String>,
    indexer_name: Option<String>,
    attrs: ItemAttributes,
}

/// Parses a `t=caps` response body into [`ParsedCaps`].
pub fn parse_caps_document(xml: &str) -> Result<ParsedCaps, CoreError> {
    let cleaned = strip_comments(xml.trim_start_matches('\u{feff}'));
    if let Some(err) = detect_error_tag(&cleaned) {
        return Ok(ParsedCaps::ProtocolError(err));
    }
    let Some(caps_head) = find_open_tag(&cleaned, "caps") else {
        return Err(CoreError::unavailable(
            "Torznab: t=caps response did not contain a <caps> root element",
        ));
    };
    let caps_slice = &cleaned[caps_head..];
    let server_title = first_tag_head(caps_slice, "server")
        .and_then(|head| attr_value(head, "title"))
        .filter(|s| !s.trim().is_empty());
    let (search_available, _) = parse_search_cap(caps_slice, "search");
    let (tv_search_available, tv_params) = parse_search_cap(caps_slice, "tv-search");
    let (movie_search_available, movie_params) = parse_search_cap(caps_slice, "movie-search");
    Ok(ParsedCaps::Caps(TorznabCaps {
        server_title,
        search_available,
        tv_search_available,
        movie_search_available,
        tv_params,
        movie_params,
    }))
}

fn parse_search_cap(xml: &str, tag: &str) -> (bool, Vec<String>) {
    let Some(head) = first_tag_head(xml, tag) else {
        return (false, Vec::new());
    };
    let available = attr_value(head, "available")
        .is_some_and(|v| v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("true"));
    let params = attr_value(head, "supportedParams")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect()
        })
        .unwrap_or_default();
    (available, params)
}

/// Parses an RSS 2.0, Torznab/Newznab, or Atom 1.0 XML document into feed items.
pub fn parse_feed_document(
    xml: &str,
    format: FeedFormat,
    base_url: Option<&Url>,
) -> Result<ParsedFeed, CoreError> {
    let cleaned = strip_comments(xml.trim_start_matches('\u{feff}'));
    if let Some(err) = detect_error_tag(&cleaned) {
        return Ok(ParsedFeed::ProtocolError(err));
    }
    let has_rss = find_open_tag(&cleaned, "rss").is_some()
        || find_open_tag(&cleaned, "rdf:RDF").is_some()
        || find_open_tag(&cleaned, "RDF").is_some();
    let has_atom = find_open_tag(&cleaned, "feed").is_some();
    if !has_rss && !has_atom {
        return Err(CoreError::unavailable(
            "Torznab: response is not a valid RSS, Atom, or Torznab XML feed",
        ));
    }
    let mut items = Vec::new();
    for block in element_blocks(&cleaned, "item") {
        if let Some(item) = finalize_entry(parse_rss_item(block), format, base_url) {
            items.push(item);
        }
    }
    if items.is_empty() && has_atom {
        for block in element_blocks(&cleaned, "entry") {
            if let Some(item) = finalize_entry(parse_atom_entry(block), format, base_url) {
                items.push(item);
            }
        }
    }
    Ok(ParsedFeed::Items(items))
}

fn detect_error_tag(xml: &str) -> Option<TorznabXmlError> {
    let trimmed = skip_xml_declarations(xml);
    if find_open_tag(trimmed, "rss").is_some()
        || find_open_tag(trimmed, "feed").is_some()
        || find_open_tag(trimmed, "caps").is_some()
    {
        return None;
    }
    let head = first_tag_head(trimmed, "error")?;
    let code = attr_value(head, "code").and_then(|v| v.trim().parse::<u32>().ok());
    Some(TorznabXmlError { code })
}

fn skip_xml_declarations(mut xml: &str) -> &str {
    loop {
        let trimmed = xml.trim_start();
        if let Some(after_pi) = trimmed.strip_prefix("<?") {
            let Some(end) = after_pi.find("?>") else {
                return trimmed;
            };
            xml = &after_pi[end + 2..];
        } else {
            return trimmed;
        }
    }
}

fn parse_rss_item(block: &str) -> RawEntry {
    let mut raw = RawEntry {
        guid: tag_text_any(block, &["guid"]),
        title: tag_text_any(block, &["title"]),
        link_url: tag_text_any(block, &["link"]),
        published_at: tag_text_any(block, &["pubDate", "dc:date"]),
        indexer_name: tag_text_any(block, &["prowlarrindexer", "jackettindexer"]),
        ..RawEntry::default()
    };
    if let Some(head) = first_tag_head(block, "enclosure") {
        raw.enclosure_url = attr_value(head, "url").filter(|s| !s.trim().is_empty());
        raw.enclosure_len = attr_value(head, "length").and_then(|v| v.trim().parse::<u64>().ok());
        raw.enclosure_type = attr_value(head, "type").filter(|s| !s.trim().is_empty());
    }
    raw.attrs = parse_item_attributes(block);
    apply_inline_torrent_tags(block, &mut raw);
    raw
}

fn parse_atom_entry(block: &str) -> RawEntry {
    let mut raw = RawEntry {
        guid: tag_text_any(block, &["id"]),
        title: tag_text_any(block, &["title"]),
        published_at: tag_text_any(block, &["published", "updated"]),
        attrs: parse_item_attributes(block),
        ..RawEntry::default()
    };
    for head in all_tag_heads(block, "link") {
        let Some(href) = attr_value(head, "href")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let rel = attr_value(head, "rel").unwrap_or_default();
        let mime = attr_value(head, "type").unwrap_or_default();
        let length = attr_value(head, "length").and_then(|v| v.trim().parse::<u64>().ok());
        if is_magnet(&href) && raw.attrs.magnet_url.is_none() {
            raw.attrs.magnet_url = Some(href);
        } else if is_download_atom_link(&href, &rel, &mime) && raw.enclosure_url.is_none() {
            raw.enclosure_url = Some(href);
            raw.enclosure_len = length;
            if !mime.is_empty() {
                raw.enclosure_type = Some(mime);
            }
        } else if raw.link_url.is_none() {
            raw.link_url = Some(href);
        }
    }
    if raw.link_url.is_none() {
        raw.link_url = tag_text_any(block, &["link"]);
    }
    apply_inline_torrent_tags(block, &mut raw);
    raw
}

fn is_download_atom_link(href: &str, rel: &str, mime: &str) -> bool {
    let lower_href = href.to_ascii_lowercase();
    rel.eq_ignore_ascii_case("enclosure")
        || mime.eq_ignore_ascii_case("application/x-bittorrent")
        || mime.eq_ignore_ascii_case("application/x-nzb")
        || lower_href.ends_with(".torrent")
        || lower_href.contains("/download")
}

fn parse_item_attributes(block: &str) -> ItemAttributes {
    let mut attrs = ItemAttributes::default();
    for tag in ["torznab:attr", "newznab:attr"] {
        for head in all_tag_heads(block, tag) {
            let Some(name) = attr_value(head, "name") else {
                continue;
            };
            let Some(val) = attr_value(head, "value") else {
                continue;
            };
            apply_kv_attr(&mut attrs, name.trim(), val.trim());
        }
    }
    attrs
}

fn apply_kv_attr(attrs: &mut ItemAttributes, name: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    if name.eq_ignore_ascii_case("seeders") {
        attrs.seeders = value.parse::<u32>().ok().or(attrs.seeders);
    } else if name.eq_ignore_ascii_case("peers") {
        attrs.peers = value.parse::<u32>().ok().or(attrs.peers);
    } else if name.eq_ignore_ascii_case("size") {
        attrs.size = value.parse::<u64>().ok().or(attrs.size);
    } else if name.eq_ignore_ascii_case("infohash") {
        attrs.info_hash = InfoHash::parse(value)
            .ok()
            .or_else(|| attrs.info_hash.take());
    } else if name.eq_ignore_ascii_case("magneturl") && is_magnet(value) {
        attrs.magnet_url = Some(value.to_owned());
    } else if name.eq_ignore_ascii_case("imdb") || name.eq_ignore_ascii_case("imdbid") {
        attrs.imdb_id = normalize_imdb(value).or_else(|| attrs.imdb_id.take());
    } else if name.eq_ignore_ascii_case("tvdbid") {
        attrs.tvdb_id = value.parse::<u32>().ok().or(attrs.tvdb_id);
    } else if name.eq_ignore_ascii_case("tmdbid") {
        attrs.tmdb_id = value.parse::<u32>().ok().or(attrs.tmdb_id);
    }
}

fn apply_inline_torrent_tags(block: &str, raw: &mut RawEntry) {
    if raw.attrs.info_hash.is_none() {
        raw.attrs.info_hash =
            tag_text_any(block, &["torrent:infoHash", "nyaa:infoHash", "infohash"])
                .and_then(|v| InfoHash::parse(&v).ok());
    }
    if raw.attrs.magnet_url.is_none() {
        raw.attrs.magnet_url =
            tag_text_any(block, &["torrent:magnetURI", "magneturi"]).filter(|v| is_magnet(v));
    }
    if raw.attrs.seeders.is_none() {
        raw.attrs.seeders = tag_text_any(block, &["torrent:seeds", "nyaa:seeders", "seeders"])
            .and_then(|v| v.trim().parse::<u32>().ok());
    }
    if raw.attrs.size.is_none() {
        raw.attrs.size = tag_text_any(block, &["size", "torrent:contentLength"])
            .and_then(|v| v.trim().parse::<u64>().ok());
    }
}

fn normalize_imdb(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(digits) = trimmed
        .strip_prefix("tt")
        .or_else(|| trimmed.strip_prefix("TT"))
    {
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return Some(format!("tt{digits}"));
        }
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let val = trimmed.parse::<u64>().ok()?;
        if val > 0 {
            return Some(format!("tt{val:07}"));
        }
    }
    None
}

fn finalize_entry(
    raw: RawEntry,
    format: FeedFormat,
    base_url: Option<&Url>,
) -> Option<RssFeedItem> {
    let title = raw
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())?
        .to_owned();
    let magnet = pick_magnet(&raw);
    let http_url = pick_http_url(&raw, base_url);
    let info_hash = raw
        .attrs
        .info_hash
        .clone()
        .or_else(|| magnet.as_deref().and_then(InfoHash::from_magnet));
    let locator = build_locator(
        format,
        magnet.as_deref(),
        http_url.as_deref(),
        &info_hash,
        &raw,
    )?;
    let size_bytes = raw.attrs.size.or(raw.enclosure_len);
    let guid = raw
        .guid
        .map(|g| g.trim().to_owned())
        .filter(|g| !g.is_empty())
        .or_else(|| info_hash.as_ref().map(|h| format!("btih:{h}")))
        .or(http_url)
        .or(magnet)
        .unwrap_or_else(|| title.clone());
    Some(RssFeedItem {
        guid,
        title,
        locator,
        size_bytes,
        seeders: raw.attrs.seeders,
        peers: raw.attrs.peers,
        info_hash,
        published_at: raw.published_at.filter(|p| !p.trim().is_empty()),
        imdb_id: raw.attrs.imdb_id,
        tvdb_id: raw.attrs.tvdb_id,
        tmdb_id: raw.attrs.tmdb_id,
        indexer_name: raw.indexer_name.filter(|n| !n.trim().is_empty()),
    })
}

fn pick_magnet(raw: &RawEntry) -> Option<String> {
    for candidate in [
        raw.attrs.magnet_url.as_deref(),
        raw.enclosure_url.as_deref(),
        raw.link_url.as_deref(),
        raw.guid.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let trimmed = candidate.trim();
        if is_magnet(trimmed) {
            return Some(trimmed.to_owned());
        }
    }
    None
}

fn pick_http_url(raw: &RawEntry, base_url: Option<&Url>) -> Option<String> {
    for candidate in [
        raw.enclosure_url.as_deref(),
        raw.link_url.as_deref(),
        raw.guid.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let trimmed = candidate.trim();
        if is_magnet(trimmed) || trimmed.is_empty() {
            continue;
        }
        if let Ok(parsed) = Url::parse(trimmed) {
            if matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some() {
                return Some(parsed.to_string());
            }
            continue;
        }
        if trimmed.starts_with('/') {
            if let Some(joined) = base_url.and_then(|base| base.join(trimmed).ok()) {
                return Some(joined.to_string());
            }
        }
    }
    None
}

fn build_locator(
    format: FeedFormat,
    magnet: Option<&str>,
    http_url: Option<&str>,
    info_hash: &Option<InfoHash>,
    raw: &RawEntry,
) -> Option<Locator> {
    if let Some(uri) = magnet {
        return Some(Locator::Torrent {
            info_hash: info_hash.clone(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(uri),
            },
        });
    }
    if let Some(url) = http_url {
        let is_torrent = format == FeedFormat::Torznab
            || info_hash.is_some()
            || raw.attrs.seeders.is_some()
            || raw
                .enclosure_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("application/x-bittorrent"))
            || (format == FeedFormat::Rss
                && !looks_like_direct_hosted_file(url, &raw.enclosure_type));
        return if is_torrent {
            Some(Locator::Torrent {
                info_hash: info_hash.clone(),
                source: TorrentSource::TorrentUrl {
                    url: SensitiveUrl::new(url),
                },
            })
        } else {
            Some(Locator::HostedFile {
                url: SensitiveUrl::new(url),
            })
        };
    }
    info_hash.as_ref().map(|hash| Locator::Torrent {
        info_hash: Some(hash.clone()),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
        },
    })
}

fn looks_like_direct_hosted_file(url: &str, mime: &Option<String>) -> bool {
    if mime
        .as_deref()
        .is_some_and(|m| m.starts_with("video/") || m.eq_ignore_ascii_case("application/x-nzb"))
    {
        return true;
    }
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    [
        ".mkv", ".mp4", ".avi", ".mov", ".webm", ".zip", ".rar", ".7z", ".nzb",
    ]
    .iter()
    .any(|ext| path.ends_with(ext))
}

fn is_magnet(value: &str) -> bool {
    value
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("magnet:"))
}

/// Strips `<!-- ... -->` XML comments while leaving `<![CDATA[ ... ]]>` intact.
fn strip_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while !rest.is_empty() {
        let next_comment = rest.find("<!--");
        let next_cdata = rest.find("<![CDATA[");
        match (next_comment, next_cdata) {
            (None, _) => {
                out.push_str(rest);
                break;
            }
            (Some(c), Some(cd)) if cd < c => {
                out.push_str(&rest[..cd + "<![CDATA[".len()]);
                let after = &rest[cd + "<![CDATA[".len()..];
                if let Some(end) = after.find("]]>") {
                    out.push_str(&after[..end + 3]);
                    rest = &after[end + 3..];
                } else {
                    out.push_str(after);
                    break;
                }
            }
            (Some(c), _) => {
                out.push_str(&rest[..c]);
                let after = &rest[c + 4..];
                if let Some(end) = after.find("-->") {
                    rest = &after[end + 3..];
                } else {
                    break;
                }
            }
        }
    }
    out
}

fn is_tag_boundary(byte: Option<u8>) -> bool {
    matches!(byte, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n'))
}

/// Finds the byte offset of `<tag` with an exact tag-name boundary, case-insensitively.
fn find_open_tag(xml: &str, tag: &str) -> Option<usize> {
    let bytes = xml.as_bytes();
    let tag_bytes = tag.as_bytes();
    let needed = 1 + tag_bytes.len();
    let mut i = 0;
    while i + needed < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1..i + needed].eq_ignore_ascii_case(tag_bytes)
            && is_tag_boundary(bytes.get(i + needed).copied())
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Finds the byte index of the closing `>` of a tag head, ignoring `>` inside quotes.
fn find_tag_end(xml: &str) -> Option<usize> {
    let bytes = xml.as_bytes();
    let mut quote: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

/// Finds the byte offset of `</tag>` (with optional whitespace before `>`), case-insensitively.
fn find_close_tag(xml: &str, tag: &str) -> Option<(usize, usize)> {
    let bytes = xml.as_bytes();
    let tag_bytes = tag.as_bytes();
    let prefix_len = 2 + tag_bytes.len();
    let mut i = 0;
    while i + prefix_len < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
            && bytes[i + 2..i + prefix_len].eq_ignore_ascii_case(tag_bytes)
        {
            let mut j = i + prefix_len;
            while bytes.get(j).is_some_and(u8::is_ascii_whitespace) {
                j += 1;
            }
            if bytes.get(j) == Some(&b'>') {
                return Some((i, j + 1));
            }
        }
        i += 1;
    }
    None
}

fn element_blocks<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(open) = find_open_tag(rest, tag) {
        let from_open = &rest[open..];
        let Some(head_end) = find_tag_end(from_open) else {
            break;
        };
        let head = &from_open[..=head_end];
        if head.trim_end_matches('>').trim_end().ends_with('/') {
            out.push(head);
            rest = &from_open[head_end + 1..];
            continue;
        }
        let body_and_after = &from_open[head_end + 1..];
        let Some((_, close_after)) = find_close_tag(body_and_after, tag) else {
            break;
        };
        let total = head_end + 1 + close_after;
        out.push(&from_open[..total]);
        rest = &from_open[total..];
    }
    out
}

fn first_tag_head<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let start = find_open_tag(xml, tag)?;
    let from = &xml[start..];
    let end = find_tag_end(from)?;
    Some(&from[..=end])
}

fn all_tag_heads<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = find_open_tag(rest, tag) {
        let from = &rest[start..];
        let Some(end) = find_tag_end(from) else {
            break;
        };
        out.push(&from[..=end]);
        rest = &from[end + 1..];
    }
    out
}

fn tag_text_any(xml: &str, tags: &[&str]) -> Option<String> {
    tags.iter().find_map(|tag| tag_text(xml, tag))
}

fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let start = find_open_tag(xml, tag)?;
    let from = &xml[start..];
    let head_end = find_tag_end(from)?;
    let head = &from[..=head_end];
    if head.trim_end_matches('>').trim_end().ends_with('/') {
        return Some(String::new());
    }
    let after_head = &from[head_end + 1..];
    let (close_start, _) = find_close_tag(after_head, tag)?;
    Some(decode_xml_text(&after_head[..close_start]))
}

/// Extracts an attribute value from a `<tag ...>` slice, matching whole attribute
/// names case-insensitively across single or double quotes in any order.
pub fn attr_value(head: &str, target: &str) -> Option<String> {
    let inner = head
        .strip_prefix('<')
        .unwrap_or(head)
        .trim_end_matches('>')
        .trim_end_matches('/');
    let bytes = inner.as_bytes();
    // Skip tag name.
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = &inner[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if bytes.get(i) != Some(&b'=') {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let Some(&quote) = bytes.get(i).filter(|&&b| b == b'"' || b == b'\'') else {
            continue;
        };
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let raw_val = &inner[val_start..i];
        if i < bytes.len() {
            i += 1;
        }
        if name.eq_ignore_ascii_case(target) {
            return Some(unescape_entities(raw_val));
        }
    }
    None
}

/// Decodes element text, keeping `<![CDATA[...]]>` literal and unescaping XML
/// entities everywhere outside CDATA sections.
pub fn decode_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(cd) = rest.find("<![CDATA[") {
        out.push_str(&unescape_entities(&rest[..cd]));
        let after = &rest[cd + "<![CDATA[".len()..];
        if let Some(end) = after.find("]]>") {
            out.push_str(&after[..end]);
            rest = &after[end + 3..];
        } else {
            out.push_str(after);
            return out.trim().to_owned();
        }
    }
    out.push_str(&unescape_entities(rest));
    out.trim().to_owned()
}

/// Single-pass XML entity decoder (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`,
/// `&#123;`, `&#x1F4;`), avoiding chained-replace double-unescaping bugs.
pub fn unescape_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        let Some(semi) = after_amp.find(';') else {
            out.push('&');
            rest = after_amp;
            continue;
        };
        let entity = &after_amp[..semi];
        if let Some(decoded) = resolve_entity(entity) {
            out.push(decoded);
            rest = &after_amp[semi + 1..];
        } else {
            out.push('&');
            rest = after_amp;
        }
    }
    out.push_str(rest);
    out
}

fn resolve_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let num = entity.strip_prefix('#')?;
            let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                num.parse::<u32>().ok()?
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "abcdef0123456789abcdef0123456789abcdef01";

    #[test]
    fn unescapes_named_decimal_hex_and_cdata_without_double_decoding() {
        let raw = "A &amp; B &lt;1080p&gt; &quot;Cut&quot; &apos;v2&apos; &#39;ok&#39; &#x2605; &amp;lt;keep&amp;gt;";
        assert_eq!(
            unescape_entities(raw),
            "A & B <1080p> \"Cut\" 'v2' 'ok' ★ &lt;keep&gt;"
        );
        let cdata = "<![CDATA[[SubsPlease] Show & Tell <1080p>.mkv]]> &amp; Extras";
        assert_eq!(
            decode_xml_text(cdata),
            "[SubsPlease] Show & Tell <1080p>.mkv & Extras"
        );
    }

    #[test]
    fn parses_torznab_attributes_enclosure_and_caps() {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <!-- <item><title>Commented Out</title></item> -->
            <rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
              <channel>
                <item>
                  <guid>https://tracker.test/details/77</guid>
                  <title><![CDATA[The.Matrix.1999.2160p.UHD.BluRay.x265]]></title>
                  <pubDate>Wed, 16 Dec 2026 10:00:00 +0000</pubDate>
                  <enclosure url="https://tracker.test/dl/77.torrent" length="1024" type="application/x-bittorrent"/>
                  <torznab:attr name="size" value="26843545600"/>
                  <torznab:attr value="84" name='seeders'/>
                  <torznab:attr name="peers" value="95"/>
                  <torznab:attr name="infohash" value="{HASH}"/>
                  <torznab:attr name="magneturl" value="magnet:?xt=urn:btih:{HASH}&amp;dn=The.Matrix"/>
                  <torznab:attr name="imdb" value="0133093"/>
                  <torznab:attr name="tmdbid" value="603"/>
                  <torznab:attr name="tvdbid" value="1234"/>
                </item>
              </channel>
            </rss>"#
        );
        let ParsedFeed::Items(items) =
            parse_feed_document(&xml, FeedFormat::Torznab, None).unwrap()
        else {
            panic!("expected items");
        };
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.guid, "https://tracker.test/details/77");
        assert_eq!(item.title, "The.Matrix.1999.2160p.UHD.BluRay.x265");
        assert_eq!(item.size_bytes, Some(26_843_545_600));
        assert_eq!(item.seeders, Some(84));
        assert_eq!(item.peers, Some(95));
        assert_eq!(item.info_hash.as_ref().map(InfoHash::as_str), Some(HASH));
        assert_eq!(item.imdb_id.as_deref(), Some("tt0133093"));
        assert_eq!(item.tmdb_id, Some(603));
        assert_eq!(item.tvdb_id, Some(1234));
        assert!(matches!(
            &item.locator,
            Locator::Torrent {
                source: TorrentSource::Magnet { uri },
                ..
            } if uri.expose() == format!("magnet:?xt=urn:btih:{HASH}&dn=The.Matrix")
        ));
    }

    #[test]
    fn parses_atom_entries_with_enclosure_and_alternate_links() {
        let atom = r#"<?xml version="1.0" encoding="utf-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <title>Tracker Atom</title>
          <entry>
            <id>urn:uuid:entry-1</id>
            <title>Show.S01E05.1080p.WEB-DL &amp; Subs</title>
            <published>2026-12-16T08:30:00Z</published>
            <link rel="alternate" type="text/html" href="https://tracker.test/view/1"/>
            <link rel="enclosure" type="application/x-bittorrent" length="1500000" href="https://tracker.test/dl/1.torrent"/>
          </entry>
        </feed>"#;
        let ParsedFeed::Items(items) = parse_feed_document(atom, FeedFormat::Rss, None).unwrap()
        else {
            panic!("expected atom items");
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].guid, "urn:uuid:entry-1");
        assert_eq!(items[0].title, "Show.S01E05.1080p.WEB-DL & Subs");
        assert_eq!(items[0].size_bytes, Some(1_500_000));
        assert_eq!(
            items[0].published_at.as_deref(),
            Some("2026-12-16T08:30:00Z")
        );
        assert!(matches!(
            &items[0].locator,
            Locator::Torrent {
                source: TorrentSource::TorrentUrl { url },
                ..
            } if url.expose() == "https://tracker.test/dl/1.torrent"
        ));
    }
}
