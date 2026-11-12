//! The one parser for Fshare links, used when a link is pasted and when it is
//! resolved (`ACCEPTANCE.md` B-FSH-12; legacy had two that disagreed,
//! `specs/fshare.md` rules 3 and 55).

use flasharr_core::domain::CoreError;
use reqwest::Url;

/// File or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    File,
    Folder,
}

/// A parsed Fshare link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FshareLink {
    pub kind: LinkKind,
    /// The link code after `/file/` or `/folder/`.
    pub code: String,
    /// A download token Fshare puts on some shared file links.
    pub des: Option<String>,
    /// An access token on some shared folder (and file) links.
    pub token: Option<String>,
}

/// Longest link code accepted.
const MAX_CODE_LEN: usize = 32;

impl FshareLink {
    /// Parses `http(s)://(www.)fshare.vn/file/<code>` or `/folder/<code>`, with an
    /// optional `des` and `token` query value and nothing else.
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let bad = |reason: &str| CoreError::invalid(format!("Not an Fshare link: {reason}."));
        let url = Url::parse(text.trim()).map_err(|_| bad("not a URL"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(bad("the scheme is not http or https"));
        }
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return Err(bad("it carries user info or a fragment"));
        }
        if !matches!(url.host_str(), Some("fshare.vn" | "www.fshare.vn")) {
            return Err(bad("the host is not fshare.vn"));
        }
        let segments: Vec<&str> = url
            .path_segments()
            .map(Iterator::collect)
            .unwrap_or_default();
        let (kind, code) = match segments.as_slice() {
            ["file", code] | ["file", code, ""] => (LinkKind::File, *code),
            ["folder", code] | ["folder", code, ""] => (LinkKind::Folder, *code),
            _ => return Err(bad("the path is not /file/<code> or /folder/<code>")),
        };
        if code.is_empty()
            || code.len() > MAX_CODE_LEN
            || !code.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err(bad("the link code is not valid"));
        }
        let (des, token) = parse_query(&url).map_err(bad)?;
        Ok(Self {
            kind,
            code: code.to_owned(),
            des,
            token,
        })
    }

    /// The page URL under `web_base` (normally `https://www.fshare.vn`), with
    /// its `des` and `token` values.
    pub fn page_url(&self, web_base: &Url) -> Result<Url, CoreError> {
        let segment = match self.kind {
            LinkKind::File => "file",
            LinkKind::Folder => "folder",
        };
        let mut url = web_base
            .join(&format!("/{segment}/{}", self.code))
            .map_err(|_| CoreError::invalid("cannot build the Fshare page URL"))?;
        {
            let mut query = url.query_pairs_mut();
            if let Some(des) = &self.des {
                query.append_pair("des", des);
            }
            if let Some(token) = &self.token {
                query.append_pair("token", token);
            }
        }
        if url.query() == Some("") {
            url.set_query(None);
        }
        Ok(url)
    }
}

fn parse_query(url: &Url) -> Result<(Option<String>, Option<String>), &'static str> {
    let mut des = None;
    let mut token = None;
    for (key, value) in url.query_pairs() {
        let slot = match key.as_ref() {
            "des" => &mut des,
            "token" => &mut token,
            _ => return Err("it has a query parameter other than des or token"),
        };
        if slot.is_some() || value.is_empty() {
            return Err("a des or token value is empty or repeated");
        }
        *slot = Some(value.into_owned());
    }
    Ok((des, token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_file_and_folder_links_with_or_without_tokens() {
        let cases = [
            (
                "https://www.fshare.vn/file/ABC123",
                LinkKind::File,
                None,
                None,
            ),
            ("https://fshare.vn/file/ABC123/", LinkKind::File, None, None),
            (
                "http://www.fshare.vn/file/ABC123",
                LinkKind::File,
                None,
                None,
            ),
            (
                "https://www.fshare.vn/file/ABC123?des=71f5561d15",
                LinkKind::File,
                Some("71f5561d15"),
                None,
            ),
            (
                "https://www.fshare.vn/folder/XYZ9?token=1700000000",
                LinkKind::Folder,
                None,
                Some("1700000000"),
            ),
            (
                "https://www.fshare.vn/file/ABC123?des=d1&token=t1",
                LinkKind::File,
                Some("d1"),
                Some("t1"),
            ),
        ];
        for (text, kind, des, token) in cases {
            let link = FshareLink::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(link.kind, kind, "{text}");
            assert_eq!(link.des.as_deref(), des, "{text}");
            assert_eq!(link.token.as_deref(), token, "{text}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        for text in [
            "https://www.fshare.vn/file/",
            "https://www.fshare.vn/file/AB-12",
            "https://www.fshare.vn/file/ABC/extra",
            "https://www.fshare.vn/video/ABC",
            "https://evil.test/file/ABC",
            "https://fshare.vn.evil.test/file/ABC",
            "https://u:p@www.fshare.vn/file/ABC",
            "https://www.fshare.vn/file/ABC#x",
            "https://www.fshare.vn/file/ABC?ref=x",
            "https://www.fshare.vn/file/ABC?des=",
            "https://www.fshare.vn/file/ABC?des=a&des=b",
            "ftp://www.fshare.vn/file/ABC",
            "not a link",
        ] {
            assert!(FshareLink::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn page_urls_keep_the_tokens() {
        let base = Url::parse("https://www.fshare.vn").unwrap();
        let link = FshareLink::parse("http://fshare.vn/file/ABC?des=d1").unwrap();
        assert_eq!(
            link.page_url(&base).unwrap().as_str(),
            "https://www.fshare.vn/file/ABC?des=d1"
        );
        let bare = FshareLink::parse("https://fshare.vn/folder/F1").unwrap();
        assert_eq!(
            bare.page_url(&base).unwrap().as_str(),
            "https://www.fshare.vn/folder/F1"
        );
    }
}
