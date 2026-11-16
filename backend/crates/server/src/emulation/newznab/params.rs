//! Newznab query parameter extraction.
//!
//! All fields are optional except `t`; unknown parameters are ignored (E8).

use axum::http::HeaderMap;

/// Which endpoint is requested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TValue {
    Caps,
    Search,
    TvSearch,
    Movie,
    /// An unrecognised value is preserved for the error response.
    Unknown(String),
}

impl TValue {
    pub fn parse(s: &str) -> Self {
        match s {
            "caps" => Self::Caps,
            "search" => Self::Search,
            "tvsearch" => Self::TvSearch,
            "movie" => Self::Movie,
            other => Self::Unknown(other.to_owned()),
        }
    }
}

/// All recognised Newznab query parameters.
#[derive(Debug, Clone, Default)]
pub struct NewznabParams {
    pub t: Option<TValue>,
    pub q: Option<String>,
    pub season: Option<u32>,
    pub ep: Option<u32>,
    pub tmdbid: Option<u32>,
    pub imdbid: Option<String>,
    pub tvdbid: Option<u32>,
    pub cat: Option<String>,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
    pub apikey: Option<String>,
}

impl NewznabParams {
    /// Parses from a URL query string (`?key=val&...`).
    pub fn from_query(query: Option<&str>) -> Self {
        let mut params = Self::default();
        let query = query.unwrap_or("");
        for pair in query.split('&') {
            let (key, val) = match pair.split_once('=') {
                Some((k, v)) => (k, decode_component(v)),
                None => continue,
            };
            match key {
                "t" => params.t = Some(TValue::parse(&val)),
                "q" => {
                    let q = val.trim().to_owned();
                    if !q.is_empty() {
                        params.q = Some(q);
                    }
                }
                "season" => params.season = val.parse().ok(),
                "ep" => params.ep = val.parse().ok(),
                "tmdbid" => params.tmdbid = val.parse().ok(),
                "imdbid" => {
                    let v = val.trim().to_owned();
                    if !v.is_empty() {
                        params.imdbid = Some(v);
                    }
                }
                "tvdbid" => params.tvdbid = val.parse().ok(),
                "cat" => {
                    let v = val.trim().to_owned();
                    if !v.is_empty() {
                        params.cat = Some(v);
                    }
                }
                "offset" => params.offset = val.parse().ok(),
                "limit" => params.limit = val.parse().ok(),
                "apikey" => {
                    let v = val.trim().to_owned();
                    if !v.is_empty() {
                        params.apikey = Some(v);
                    }
                }
                _ => {}
            }
        }
        params
    }
}

/// Extracts the API key from a request: X-Api-Key header first, then params.
pub fn extract_api_key<'a>(headers: &'a HeaderMap, params: &'a NewznabParams) -> Option<&'a str> {
    if let Some(h) = headers.get("x-api-key") {
        if let Ok(v) = h.to_str() {
            let v = v.trim();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    params.apikey.as_deref()
}

/// Percent-decode a single query-string component.
pub fn decode_component(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let mut iter = s.bytes();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let h1 = iter.next().and_then(hex_digit);
            let h2 = iter.next().and_then(hex_digit);
            match (h1, h2) {
                (Some(h), Some(l)) => bytes.push(h << 4 | l),
                _ => bytes.push(b'%'),
            }
        } else if b == b'+' {
            bytes.push(b' ');
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_fields_and_ignores_unknown() {
        let p = NewznabParams::from_query(Some(
            "t=tvsearch&q=Show+Name&season=2&ep=5&tvdbid=99&apikey=abc&unknown=x",
        ));
        assert_eq!(p.t, Some(TValue::TvSearch));
        assert_eq!(p.q.as_deref(), Some("Show Name"));
        assert_eq!(p.season, Some(2));
        assert_eq!(p.ep, Some(5));
        assert_eq!(p.tvdbid, Some(99));
        assert_eq!(p.apikey.as_deref(), Some("abc"));
    }

    #[test]
    fn empty_q_treated_as_absent() {
        let p = NewznabParams::from_query(Some("q=&t=search"));
        assert!(p.q.is_none());
    }

    #[test]
    fn percent_decode() {
        let p = NewznabParams::from_query(Some("q=Hello%20World&t=search"));
        assert_eq!(p.q.as_deref(), Some("Hello World"));
    }

    #[test]
    fn unknown_t_preserved() {
        let p = NewznabParams::from_query(Some("t=something"));
        assert!(matches!(p.t, Some(TValue::Unknown(_))));
    }

    #[test]
    fn paging_params_parsed() {
        let p = NewznabParams::from_query(Some("offset=100&limit=50"));
        assert_eq!(p.offset, Some(100));
        assert_eq!(p.limit, Some(50));
    }
}
