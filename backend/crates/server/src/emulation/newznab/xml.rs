//! RSS feed builder, item titles and Newznab error XML
//! (spec emulation.md section 4, E10, E26, E27, X2).
//!
//! Items are written in the order specified in section 4:
//! title, guid, link, size, pubDate, enclosure, newznab:attr(guid),
//! newznab:attr(category subcat), newznab:attr(category parent),
//! newznab:attr(size).

use std::time::SystemTime;

/// Newznab error codes from the protocol documentation.
/// Code 100 = "Incorrect user credentials".
/// Code 300 = "No such function" (unknown t=).
/// Code 200 = "Missing parameter".
pub mod error_codes {
    pub const BAD_API_KEY: u32 = 100;
    pub const UNKNOWN_FUNCTION: u32 = 300;
    pub const MISSING_PARAMETER: u32 = 200;
}

/// One item ready for the feed.
pub struct FeedItem {
    pub title: String,
    pub guid: String,
    pub link: String,
    pub size_bytes: u64,
    pub pub_date_rfc2822: String,
    pub category_subcat: u32,
    pub category_parent: u32,
}

/// RFC 2822 date for the current time, e.g. `Thu, 01 Jan 2026 00:00:00 +0000`.
///
/// Every item's `pubDate` is the time of the response (E26).
pub fn rfc2822_now() -> String {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    epoch_secs_to_rfc2822(secs)
}

/// Converts a Unix epoch (UTC seconds) to RFC 2822.
pub fn epoch_secs_to_rfc2822(secs: u64) -> String {
    let days_since_epoch = secs / 86400;
    let time_of_day = secs % 86400;
    let hh = time_of_day / 3600;
    let mm = (time_of_day % 3600) / 60;
    let ss = time_of_day % 60;
    let (year, month, day) = days_to_ymd(days_since_epoch);
    let dow = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days_since_epoch as usize % 7];
    let month_name = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][month as usize - 1];
    format!("{dow}, {day:02} {month_name} {year} {hh:02}:{mm:02}:{ss:02} +0000")
}

fn days_to_ymd(days: u64) -> (u64, u64, u64) {
    // Gregorian cycles start in March, so leap days end each four-year cycle.
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    year += u64::from(month <= 2);
    (year, month, day)
}

/// What the title is built from.
pub struct TitleParts<'a> {
    /// The raw release or file name.
    pub release_name: &'a str,
    /// The known title of the media (`None` when the client sent no usable id).
    pub media_title: Option<&'a str>,
    pub year: Option<u16>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub resolution: Option<&'a str>,
    pub source: Option<&'a str>,
    pub video_codec: Option<&'a str>,
    pub audio_codec: Option<&'a str>,
    /// File extension without the dot; `mkv` when unknown.
    pub extension: Option<&'a str>,
}

/// Builds a Sonarr/Radarr parseable item title (E27).
///
/// With a media title: punctuation stripped, spaces between tokens, then
/// year, `SxxEyy`/`Sxx`, resolution, source, video and audio codec, and a
/// `-Flasharr` group tag before the extension. Radarr's release parser
/// needs the year and a group tag to accept the name (A-M5-3: prior dot-
/// separated names without a year were rejected as "Unable to parse
/// release"). Without a media title, the raw release name is kept (E28 —
/// the fix keeps the name rather than inventing `Unknown`).
pub fn synthesize_title(parts: &TitleParts<'_>) -> String {
    let Some(media_title) = parts.media_title.filter(|t| !t.trim().is_empty()) else {
        return parts.release_name.to_owned();
    };
    let cleaned: String = media_title
        .chars()
        .filter(|c| !matches!(c, ':' | '?' | '!' | ','))
        .collect();
    let mut tokens: Vec<String> = cleaned.split_whitespace().map(str::to_owned).collect();
    if let Some(year) = parts.year {
        tokens.push(year.to_string());
    }
    if let Some(season) = parts.season {
        match parts.episode {
            Some(episode) => tokens.push(format!("S{season:02}E{episode:02}")),
            None => tokens.push(format!("S{season:02}")),
        }
    }
    for token in [
        parts.resolution,
        parts.source,
        parts.video_codec,
        parts.audio_codec,
    ]
    .into_iter()
    .flatten()
    {
        if !token.is_empty() {
            tokens.push(token.to_owned());
        }
    }
    let extension = parts.extension.unwrap_or("mkv");
    format!("{}-Flasharr.{}", tokens.join(" "), extension)
}

/// The file extension of a release name, when it has one.
pub fn extension_of(name: &str) -> Option<&str> {
    let (_, ext) = name.rsplit_once('.')?;
    (!ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()))
        .then_some(ext)
}

/// Builds an RSS feed of one page of `items`.
///
/// `offset` is the index of the first item on this page and `total` the number of
/// items across all pages, so a client can page with `offset` and `limit`.
pub fn build_feed(items: &[FeedItem], offset: usize, total: usize) -> String {
    let description = if total == 0 {
        "No results found"
    } else {
        "Fshare search results"
    };

    let mut out = String::with_capacity(512 + items.len() * 400);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<rss version=\"2.0\" ");
    out.push_str("xmlns:atom=\"http://www.w3.org/2005/Atom\" ");
    out.push_str("xmlns:newznab=\"http://www.newznab.com/DTD/2010/feeds/attributes/\" ");
    out.push_str("xmlns:torznab=\"http://torznab.com/schemas/2015/feed\">\n");
    out.push_str("<channel>\n");
    out.push_str("<title>Fshare Indexer</title>\n");
    out.push_str("<description>");
    xml_escape_into(&mut out, description);
    out.push_str("</description>\n");
    out.push_str(&format!(
        "<newznab:response offset=\"{offset}\" total=\"{total}\"/>\n"
    ));

    for item in items {
        out.push_str("<item>\n");

        out.push_str("<title>");
        xml_escape_into(&mut out, &item.title);
        out.push_str("</title>\n");

        out.push_str("<guid isPermaLink=\"false\">");
        xml_escape_into(&mut out, &item.guid);
        out.push_str("</guid>\n");

        out.push_str("<link>");
        xml_escape_into(&mut out, &item.link);
        out.push_str("</link>\n");

        out.push_str("<size>");
        out.push_str(&item.size_bytes.to_string());
        out.push_str("</size>\n");

        out.push_str("<pubDate>");
        xml_escape_into(&mut out, &item.pub_date_rfc2822);
        out.push_str("</pubDate>\n");

        out.push_str("<enclosure url=\"");
        xml_escape_attr_into(&mut out, &item.link);
        out.push_str(&format!(
            "\" length=\"{}\" type=\"application/x-nzb\"/>\n",
            item.size_bytes
        ));

        out.push_str("<newznab:attr name=\"guid\" value=\"");
        xml_escape_attr_into(&mut out, &item.guid);
        out.push_str("\"/>\n");

        out.push_str(&format!(
            "<newznab:attr name=\"category\" value=\"{}\"/>\n",
            item.category_subcat
        ));
        out.push_str(&format!(
            "<newznab:attr name=\"category\" value=\"{}\"/>\n",
            item.category_parent
        ));

        out.push_str(&format!(
            "<newznab:attr name=\"size\" value=\"{}\"/>\n",
            item.size_bytes
        ));

        out.push_str("</item>\n");
    }

    out.push_str("</channel>\n");
    out.push_str("</rss>");
    out
}

/// Builds a Newznab error XML document (X2, Q1 fix: distinct codes per error type).
pub fn build_error(code: u32, message: &str) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<error code=\"");
    out.push_str(&code.to_string());
    out.push_str("\" description=\"");
    xml_escape_attr_into(&mut out, message);
    out.push_str("\" />");
    out
}

/// XML-escapes text content (`<`, `>`, `&`).
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    xml_escape_into(&mut out, s);
    out
}

fn xml_escape_into(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}

/// XML-escapes an attribute value (also escapes `"` and `'`).
pub fn xml_escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    xml_escape_attr_into(&mut out, s);
    out
}

fn xml_escape_attr_into(out: &mut String, s: &str) {
    xml_escape_into(out, s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_gregorian_leap_years() {
        for (seconds, expected) in [
            (0, "Thu, 01 Jan 1970 00:00:00 +0000"),
            (68_169_600, "Tue, 29 Feb 1972 00:00:00 +0000"),
            (951_782_400, "Tue, 29 Feb 2000 00:00:00 +0000"),
            (1_767_225_600, "Thu, 01 Jan 2026 00:00:00 +0000"),
            (4_107_542_400, "Mon, 01 Mar 2100 00:00:00 +0000"),
        ] {
            assert_eq!(epoch_secs_to_rfc2822(seconds), expected);
        }
    }

    #[test]
    fn empty_feed_golden() {
        let xml = build_feed(&[], 0, 0);
        assert!(xml.contains("No results found"), "{xml}");
        assert!(
            xml.contains(r#"<newznab:response offset="0" total="0"/>"#),
            "{xml}"
        );
        assert!(!xml.contains("<item>"), "{xml}");
        assert!(xml.starts_with("<?xml"));
        assert!(xml.ends_with("</rss>"));
    }

    #[test]
    fn feed_with_one_item_golden() {
        let item = FeedItem {
            title: "Show.S01E01.1080p.WEB-DL.-FShare.mkv".to_owned(),
            guid: "fshare://abc123".to_owned(),
            link: "http://localhost:8484/newznab/api/download?fcode=abc123&apikey=key".to_owned(),
            size_bytes: 1_073_741_824,
            pub_date_rfc2822: "Thu, 29 Jan 2024 00:00:00 +0000".to_owned(),
            category_subcat: 5040,
            category_parent: 5000,
        };
        let xml = build_feed(&[item], 0, 1);
        assert!(xml.contains(r#"total="1""#), "{xml}");
        assert!(
            xml.contains("<title>Show.S01E01.1080p.WEB-DL.-FShare.mkv</title>"),
            "{xml}"
        );
        assert!(
            xml.contains("<guid isPermaLink=\"false\">fshare://abc123</guid>"),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<newznab:attr name="category" value="5040"/>"#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<newznab:attr name="category" value="5000"/>"#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<newznab:attr name="size" value="1073741824"/>"#),
            "{xml}"
        );
        // order check: title before guid before link before size before pubDate
        let title_pos = xml.find("<title>Show").unwrap();
        let guid_pos = xml.find("<guid").unwrap();
        let link_pos = xml.find("<link>").unwrap();
        let size_pos = xml.find("<size>").unwrap();
        let pub_pos = xml.find("<pubDate>").unwrap();
        assert!(title_pos < guid_pos, "title before guid");
        assert!(guid_pos < link_pos, "guid before link");
        assert!(link_pos < size_pos, "link before size");
        assert!(size_pos < pub_pos, "size before pubDate");
    }

    #[test]
    fn error_uses_code_300_for_unknown_function() {
        let xml = build_error(error_codes::UNKNOWN_FUNCTION, "Unknown function");
        assert!(xml.contains("code=\"300\""), "{xml}");
        assert!(xml.contains("Unknown function"), "{xml}");
    }

    #[test]
    fn error_uses_code_100_for_bad_key() {
        let xml = build_error(error_codes::BAD_API_KEY, "Invalid API key");
        assert!(xml.contains("code=\"100\""), "{xml}");
    }

    #[test]
    fn xml_escaping_works_in_title() {
        let item = FeedItem {
            title: "Show & <Test> \"Quotes\"".to_owned(),
            guid: "fshare://xyz".to_owned(),
            link: "http://host/dl".to_owned(),
            size_bytes: 1,
            pub_date_rfc2822: "Thu, 01 Jan 2026 00:00:00 +0000".to_owned(),
            category_subcat: 2040,
            category_parent: 2000,
        };
        let xml = build_feed(&[item], 0, 1);
        assert!(
            xml.contains("Show &amp; &lt;Test&gt; &quot;Quotes&quot;"),
            "{xml}"
        );
    }
}
