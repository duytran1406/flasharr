//! Filename extraction and sanitization for direct HTTP and debrid links.
//!
//! Follows RFC 6266 (`Content-Disposition`) and RFC 5987 / RFC 8187
//! (`filename*=UTF-8''...` extended notation), falling back to the final
//! URL's path basename when no valid header filename is provided.

use reqwest::Url;

/// Default filename used when neither headers nor the URL name a file.
pub const DEFAULT_FILENAME: &str = "download";

/// Extracts a safe single-component filename from `Content-Disposition` or `final_url`.
pub fn extract_filename(content_disposition: Option<&str>, final_url: &Url) -> String {
    if let Some(from_header) = content_disposition.and_then(parse_content_disposition) {
        return from_header;
    }
    if let Some(from_url) = filename_from_url(final_url) {
        return from_url;
    }
    DEFAULT_FILENAME.to_owned()
}

/// Parses an RFC 6266 / RFC 5987 `Content-Disposition` header value.
///
/// Per RFC 6266 Section 4.3, `filename*` takes precedence over `filename`
/// whenever both parameters are present and `filename*` decodes cleanly.
pub fn parse_content_disposition(header: &str) -> Option<String> {
    let mut ext_filename: Option<String> = None;
    let mut plain_filename: Option<String> = None;

    for part in split_disposition_params(header).into_iter().skip(1) {
        let Some((raw_key, raw_val)) = part.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        let val = raw_val.trim();
        if key.eq_ignore_ascii_case("filename*") && ext_filename.is_none() {
            ext_filename = decode_rfc5987(val).and_then(|decoded| sanitize_filename(&decoded));
        } else if key.eq_ignore_ascii_case("filename") && plain_filename.is_none() {
            let unquoted = unquote_param(val);
            plain_filename = sanitize_filename(&unquoted);
        }
    }

    ext_filename.or(plain_filename)
}

/// Splits semicolon-delimited header parameters without breaking quoted strings.
fn split_disposition_params(header: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;

    for (idx, ch) in header.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quotes && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ';' && !in_quotes {
            parts.push(&header[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&header[start..]);
    parts
}

/// Decodes an RFC 5987 / RFC 8187 `charset'language'value` parameter.
fn decode_rfc5987(raw: &str) -> Option<String> {
    let trimmed = raw
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(raw)
        .trim();
    let (charset, rest) = trimmed.split_once('\'')?;
    let (_language, encoded) = rest.split_once('\'')?;
    let bytes = percent_decode_bytes(encoded);
    let charset_clean = charset.trim();

    if charset_clean.is_empty()
        || charset_clean.eq_ignore_ascii_case("utf-8")
        || charset_clean.eq_ignore_ascii_case("utf8")
    {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else if charset_clean.eq_ignore_ascii_case("iso-8859-1")
        || charset_clean.eq_ignore_ascii_case("latin1")
    {
        Some(bytes.into_iter().map(char::from).collect())
    } else {
        None
    }
}

/// Unquotes an RFC 2616 quoted-string (`"..."`), unescaping `\X` sequences.
fn unquote_param(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return trimmed.to_owned();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Percent-decodes `%XX` hex pairs into raw bytes, keeping literal bytes intact.
pub fn percent_decode_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[idx + 1]), hex_val(bytes[idx + 2])) {
                out.push((hi << 4) | lo);
                idx += 3;
                continue;
            }
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    out
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Extracts a filename from a URL's final non-empty path segment or query hint.
fn filename_from_url(url: &Url) -> Option<String> {
    if let Some(segments) = url.path_segments() {
        for segment in segments.rev() {
            if segment.is_empty() {
                continue;
            }
            let bytes = percent_decode_bytes(segment);
            let decoded = String::from_utf8_lossy(&bytes);
            if let Some(clean) = sanitize_filename(&decoded) {
                return Some(clean);
            }
        }
    }
    for (key, value) in url.query_pairs() {
        if matches!(key.as_ref(), "filename" | "file" | "name") {
            if let Some(clean) = sanitize_filename(&value) {
                return Some(clean);
            }
        }
    }
    None
}

/// Sanitizes a candidate filename into a safe, non-empty single path component.
///
/// Strips control characters, directory traversal components, and leading or
/// trailing dots/whitespace so the resulting filename never leaves the
/// acquisition download folder.
pub fn sanitize_filename(raw: &str) -> Option<String> {
    let no_controls: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    for component in no_controls.rsplit(['/', '\\']) {
        let trimmed = component.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            continue;
        }
        let clean = trimmed
            .trim_start_matches('.')
            .trim_end_matches(['.', ' '])
            .to_owned();
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc5987_utf8_vietnamese_filename_takes_precedence() {
        let header = "attachment; filename=\"Dat.Rung.Phuong.Nam.2023.mkv\"; \
            filename*=UTF-8''%C4%90%E1%BA%A5t%20R%E1%BB%ABng%20Ph%C6%B0%C6%A1ng%20Nam%20%282023%29%20Vietsub.mkv";
        let url = Url::parse("https://cdn.example.com/dl/file123").unwrap();
        assert_eq!(
            extract_filename(Some(header), &url),
            "Đất Rừng Phương Nam (2023) Vietsub.mkv"
        );
    }

    #[test]
    fn rfc5987_with_language_tag_and_lowercase_charset() {
        let header =
            "attachment; filename*=utf-8'vi'Mai%20-%20B%E1%BA%A3n%20%C4%90%E1%BA%B9p%204K.mkv";
        assert_eq!(
            parse_content_disposition(header).as_deref(),
            Some("Mai - Bản Đẹp 4K.mkv")
        );
    }

    #[test]
    fn quoted_filename_handles_semicolons_and_escaped_quotes() {
        let header = r#"attachment; filename="Movie; Director's \"Cut\" (2026).mkv""#;
        assert_eq!(
            parse_content_disposition(header).as_deref(),
            Some(r#"Movie; Director's "Cut" (2026).mkv"#)
        );
    }

    #[test]
    fn falls_back_to_percent_decoded_url_basename_or_default() {
        let url = Url::parse(
            "https://cdn.example.com/movies/L%E1%BA%ADt%20M%E1%BA%B7t%207%20%282024%29.mkv?sig=xyz",
        )
        .unwrap();
        assert_eq!(extract_filename(None, &url), "Lật Mặt 7 (2024).mkv");

        let root = Url::parse("https://cdn.example.com/").unwrap();
        assert_eq!(extract_filename(None, &root), "download");
    }

    #[test]
    fn sanitizes_traversal_and_control_characters() {
        assert_eq!(sanitize_filename("../.."), None);
        assert_eq!(sanitize_filename("..."), None);
        assert_eq!(
            sanitize_filename("/var/storage/Movie\0\n (2026).mkv"),
            Some("Movie (2026).mkv".to_owned())
        );
        assert_eq!(
            sanitize_filename("..\\..\\Windows\\Movie.mkv"),
            Some("Movie.mkv".to_owned())
        );
    }
}
