//! Response shapes of the Prowlarr API, and the Torznab XML parser for
//! indexers that answer XML (`specs/torrent-debrid.md` rules P3, P5-P7).

use serde::Deserialize;

use flasharr_core::domain::InfoHash;

/// `GET /api/v1/indexer` (P3).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Indexer {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub enable: bool,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub capabilities: IndexerCapabilities,
}

/// The search parameters one indexer supports, by search type.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexerCapabilities {
    #[serde(default)]
    pub search_params: Vec<String>,
    #[serde(default)]
    pub tv_search_params: Vec<String>,
    #[serde(default)]
    pub movie_search_params: Vec<String>,
}

impl Indexer {
    /// A torrent indexer that is switched on.
    pub fn is_enabled_torrent(&self) -> bool {
        self.enable && self.protocol.eq_ignore_ascii_case("torrent")
    }

    /// The parameter names an indexer accepts for one search type
    /// (`movie`, `tvsearch` or `search`).
    pub fn params_for(&self, search_type: &str) -> &[String] {
        match search_type {
            "movie" => &self.capabilities.movie_search_params,
            "tvsearch" => &self.capabilities.tv_search_params,
            _ => &self.capabilities.search_params,
        }
    }

    /// Whether the indexer lists one parameter of a search type.
    pub fn supports(&self, search_type: &str, param: &str) -> bool {
        self.params_for(search_type)
            .iter()
            .any(|value| value.eq_ignore_ascii_case(param))
    }
}

/// One result of a search, as the JSON API or the Torznab XML gave it.
///
/// The url can contain the Prowlarr API key; it never leaves the server in
/// this form (B-SEC-06). [`Item::to_candidate`] decides what is exposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub title: String,
    pub url: String,
    pub size: Option<u64>,
    pub seeders: Option<u32>,
    pub info_hash: Option<InfoHash>,
    /// The indexer's own name, when the response carries it.
    pub indexer: Option<String>,
}

impl Item {
    /// Parses the items of a JSON search response body (P5, P7). Items
    /// without a usable url are counted as discarded.
    pub fn from_json_items(body: &str, limit: usize) -> Result<(Vec<Item>, usize), String> {
        let values: Vec<serde_json::Value> =
            serde_json::from_str(body).map_err(|_| "the body is not a JSON array".to_owned())?;
        let mut discarded = 0;
        let items = values
            .iter()
            .take(limit)
            .filter_map(|value| {
                let title = string_field(value, "title").unwrap_or_else(|| "Unknown".to_owned());
                let magnet = string_field_any(value, &["magnetUrl", "magneturl", "magnet"]);
                let download = string_field_any(value, &["downloadUrl", "downloadurl", "link"]);
                let guid = string_field(value, "guid");
                let url = magnet.clone().or(download.clone()).or_else(|| {
                    guid.clone()
                        .filter(|value| looks_like_direct_download(value))
                });
                let Some(url) = url else {
                    discarded += 1;
                    return None;
                };
                let info_hash = string_field_any(
                    value,
                    &[
                        "infoHash",
                        "infohash",
                        "info_hash",
                        "torrentInfoHash",
                        "hash",
                    ],
                )
                .as_deref()
                .and_then(|value| InfoHash::parse(value).ok())
                .or_else(|| magnet.as_deref().and_then(InfoHash::from_magnet))
                .or_else(|| download.as_deref().and_then(InfoHash::from_magnet))
                .or_else(|| guid.as_deref().and_then(InfoHash::from_magnet));
                Some(Item {
                    title,
                    url,
                    size: number_field(value, "size"),
                    seeders: number_field(value, "seeders").and_then(|v| u32::try_from(v).ok()),
                    info_hash,
                    indexer: string_field(value, "indexer"),
                })
            })
            .collect();
        Ok((items, discarded))
    }

    /// Parses the items of a Torznab XML response body (P6): `enclosure url`
    /// or `link`, size and seeders from `torznab:attr` or the enclosure.
    pub fn from_torznab_items(body: &str, limit: usize) -> Vec<Item> {
        (0..limit)
            .zip(item_slices(body))
            .filter_map(|(_, slice)| parse_torznab_item(slice))
            .collect()
    }
}

fn string_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn string_field_any(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| string_field(value, key))
}

fn number_field(value: &serde_json::Value, key: &str) -> Option<u64> {
    value
        .get(key)?
        .as_u64()
        .or_else(|| value.get(key)?.as_str().and_then(|t| t.trim().parse().ok()))
}

/// A `guid` that is itself a download url (P7: `download.php?id=` or `.torrent`).
fn looks_like_direct_download(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("download.php?id=") || lower.ends_with(".torrent")
}

fn item_slices(xml: &str) -> Vec<&str> {
    let mut slices = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item") {
        let content = &rest[start..];
        if let Some(end) = content.find("</item>") {
            slices.push(&content[..end + "</item>".len()]);
            rest = &content[end + "</item>".len()..];
        } else {
            break;
        }
    }
    slices
}

fn parse_torznab_item(item: &str) -> Option<Item> {
    let title = tag_text(item, "title").unwrap_or_else(|| "Unknown".to_owned());
    let url = tag_attribute(item, "enclosure", "url").or_else(|| tag_text(item, "link"))?;
    let size = torznab_attribute(item, "size")
        .and_then(|value| value.parse().ok())
        .or_else(|| tag_attribute(item, "enclosure", "length").and_then(|v| v.parse().ok()));
    let seeders = torznab_attribute(item, "seeders").and_then(|value| value.parse().ok());
    let info_hash = torznab_attribute(item, "infohash")
        .and_then(|value| InfoHash::parse(&value).ok())
        .or_else(|| InfoHash::from_magnet(&url));
    Some(Item {
        title,
        url,
        size,
        seeders,
        info_hash,
        indexer: tag_text(item, "prowlarrindexer").or_else(|| tag_text(item, "jackettindexer")),
    })
}

/// `<tag …>text</tag>`, entities unescaped.
fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after_open = &xml[start + open.len()..];
    let content_start = after_open.find('>')? + 1;
    let close = format!("</{tag}>");
    let end = after_open.find(&close)?;
    Some(unescape(after_open.get(content_start..end)?.trim()))
}

/// `<tag attr="value">`, either attribute order, single or double quotes.
fn tag_attribute(xml: &str, tag: &str, attribute: &str) -> Option<String> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let rest = &xml[start..];
    let end = rest.find('>')?;
    attribute_in(&rest[..end], attribute)
}

/// An attribute's value inside the head of a tag, `attr="value"` or
/// `attr='value'`, either position.
fn attribute_in(head: &str, attribute: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{attribute}={quote}");
        if let Some(position) = head.find(&pattern) {
            let after = &head[position + pattern.len()..];
            let value_end = after.find(quote)?;
            return Some(unescape(&after[..value_end]));
        }
    }
    None
}

/// `<torznab:attr name="size" value="…"/>`, either attribute order.
fn torznab_attribute(xml: &str, name: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(position) = rest.find("<torznab:attr") {
        let after = &rest[position..];
        let end = after.find('>')?;
        let head = &after[..end];
        if attribute_in(head, "name").as_deref() == Some(name) {
            return attribute_in(head, "value");
        }
        rest = &after[end..];
    }
    None
}

/// Every XML entity the legacy parser knew (B-SRCH-23).
fn unescape(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "abcdef0123456789abcdef0123456789abcdef01";

    #[test]
    fn json_items_parse_in_prowlarr_shapes() {
        let body = r#"[
            {"guid":"https://indexer.test/detail/1","title":"A Movie 2010 1080p","downloadUrl":"https://indexer.test/download/1?apikey=K","infoHash":"HASHX","size":1610612736,"seeders":42,"indexer":"Indexer A"},
            {"guid":"magnet:?xt=urn:btih:XYZ","title":"A Show S01E02","magnetUrl":"magnet:?xt=urn:btih:HEX","seeders":"7"},
            {"title":"No url item"}
        ]"#
        .replace("HASHX", HASH)
        .replace("HEX", HASH);
        let (items, discarded) = Item::from_json_items(&body, 10).unwrap();
        assert_eq!(discarded, 1);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "A Movie 2010 1080p");
        assert_eq!(items[0].url, "https://indexer.test/download/1?apikey=K");
        assert_eq!(items[0].size, Some(1_610_612_736));
        assert_eq!(items[0].seeders, Some(42));
        assert_eq!(items[0].indexer.as_deref(), Some("Indexer A"));
        assert_eq!(items[1].url, format!("magnet:?xt=urn:btih:{HASH}"));
        assert_eq!(items[1].seeders, Some(7));
        assert_eq!(
            items[1].info_hash.as_ref().map(InfoHash::as_str),
            Some(HASH)
        );
    }

    #[test]
    fn a_json_guid_that_is_a_download_counts_as_the_url() {
        let body = r#"[{"title":"X","guid":"https://i.test/download.php?id=9"}]"#.to_owned();
        let (items, _) = Item::from_json_items(&body, 10).unwrap();
        assert_eq!(items[0].url, "https://i.test/download.php?id=9");
        let body = r#"[{"title":"Y","guid":"https://i.test/t.torrent","size":"5"}]"#.to_owned();
        let (items, _) = Item::from_json_items(&body, 10).unwrap();
        assert_eq!(items[0].size, Some(5));
    }

    #[test]
    fn torznab_items_parse_with_entities_and_both_attribute_orders() {
        let xml = r#"<rss><channel>
            <item>
                <title>A &amp; B &lt;1080p&gt; &quot;Good&quot; &#39;Nice&#39;</title>
                <link>https://indexer.test/dl/1</link>
                <torznab:attr name="size" value="2048"/>
                <torznab:attr name="seeders" value="12"/>
                <torznab:attr name="infohash" value="HASH1"/>
            </item>
            <item>
                <title>Second</title>
                <enclosure url="https://indexer.test/dl/2" length="4096" type="application/x-bittorrent"/>
                <torznab:attr value="13" name="seeders"/>
            </item>
        </channel></rss>"#
            .replace("HASH1", HASH);
        let items = Item::from_torznab_items(&xml, 10);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "A & B <1080p> \"Good\" 'Nice'");
        assert_eq!(items[0].url, "https://indexer.test/dl/1");
        assert_eq!(items[0].size, Some(2048));
        assert_eq!(items[0].seeders, Some(12));
        assert_eq!(
            items[0].info_hash.as_ref().map(InfoHash::as_str),
            Some(HASH)
        );
        assert_eq!(items[1].url, "https://indexer.test/dl/2");
        assert_eq!(items[1].size, Some(4096));
        assert_eq!(items[1].seeders, Some(13));
    }

    #[test]
    fn both_parsers_agree_on_the_same_release() {
        let json = r#"[{"title":"Same 2010","downloadUrl":"https://i.test/dl/1","size":2048,"seeders":12,"indexer":"I"}]"#;
        let xml = r#"<rss><channel><item>
            <title>Same 2010</title><link>https://i.test/dl/1</link>
            <prowlarrindexer>I</prowlarrindexer>
            <torznab:attr name="size" value="2048"/>
            <torznab:attr name="seeders" value="12"/>
        </item></channel></rss>"#;
        let (json_items, _) = Item::from_json_items(json, 10).unwrap();
        let xml_items = Item::from_torznab_items(xml, 10);
        assert_eq!(json_items, xml_items);
    }

    #[test]
    fn the_item_limit_is_applied() {
        let body =
            r#"[{"title":"A","link":"https://i.test/1"},{"title":"B","link":"https://i.test/2"}]"#;
        let (items, _) = Item::from_json_items(body, 1).unwrap();
        assert_eq!(items.len(), 1);
    }
}
