//! Response shapes of the TVDB v4 endpoints Flasharr calls.
//!
//! TVDB wraps every answer in `{ "status", "data": … }`; [`Envelope`] is that
//! wrapper. `data` is declared as the concrete shape for each endpoint. The
//! field names are the ones the legacy untyped reader consumed, kept as typed
//! serde models here.

use serde::Deserialize;

/// The `{ status, data }` wrapper every TVDB v4 answer uses.
#[derive(Debug, Clone, Deserialize)]
pub struct Envelope<T> {
    pub status: Option<String>,
    pub data: Option<T>,
}

/// The `data` of `POST /login`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LoginData {
    pub token: String,
}

/// The `data` of `GET /series/{id}` and `/series/{id}/extended`.
///
/// TVDB v4 answers in camelCase (`firstAired`, `nameTranslations`), so the
/// records rename snake_case fields to it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesRecord {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub image: Option<String>,
    pub year: Option<String>,
    pub first_aired: Option<String>,
    #[serde(default)]
    pub aliases: Vec<Alias>,
    #[serde(default)]
    pub translations: serde_json::Map<String, serde_json::Value>,
    /// Present on `/extended`; `None` otherwise.
    pub seasons: Option<Vec<SeasonRecord>>,
    /// Character roster present on `/extended` with character & actor portraits.
    #[serde(default)]
    pub characters: Vec<CharacterRecord>,
    /// External identifiers (IMDb, TMDB, etc.) present on `/extended`.
    #[serde(default)]
    pub remote_ids: Vec<RemoteId>,
}

/// One external identifier entry from TVDB `/series/{id}/extended`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteId {
    pub id: Option<String>,
    pub source_name: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<u32>,
}

/// One character entry from TVDB `/series/{id}/extended`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterRecord {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub people_id: Option<u64>,
    pub person_name: Option<String>,
    pub image: Option<String>,
    #[serde(alias = "personImgURL")]
    pub person_img_url: Option<String>,
    pub people_type: Option<String>,
    pub sort: Option<u32>,
}

/// One alias of a series. `language` is TVDB's name for what the legacy code
/// called `country`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Alias {
    pub name: Option<String>,
    pub language: Option<String>,
}

/// One season of a series.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonRecord {
    pub id: Option<u64>,
    pub number: u32,
    #[serde(default)]
    pub name_translations: Vec<String>,
}

/// The `data` of `GET /series/{id}/episodes/{order}`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct EpisodePage {
    #[serde(default, deserialize_with = "null_as_empty_vec")]
    pub episodes: Vec<Episode>,
}

fn null_as_empty_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// One episode. TVDB names the season `seasonNumber` and the episode `number`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub id: Option<u64>,
    pub season_number: Option<u32>,
    pub number: Option<u32>,
    pub name: Option<String>,
    pub aired: Option<String>,
}

/// The `links.next` of a paged answer, for the episode pages.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Links {
    pub next: Option<u64>,
}

/// A paged answer: `Envelope` plus `links`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Paged<T> {
    #[serde(default)]
    pub data: Option<T>,
    #[serde(default)]
    pub links: Links,
}

/// One result of `GET /search?query=…&type=series`.
///
/// TVDB v4 spells the id `tvdbId` (camelCase, like every other record), but
/// some older answers use `tvdb_id`; the alias accepts both.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    #[serde(alias = "tvdb_id")]
    pub tvdb_id: Option<String>,
    pub name: Option<String>,
    pub year: Option<String>,
    pub image_url: Option<String>,
}

/// The `data` of `GET /search`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SearchPage {
    #[serde(default)]
    pub results: Vec<SearchResult>,
}

/// The year of a series: `year` when parseable, else the first four characters
/// of `firstAired` (the legacy order, `tvdb_service.rs:186-194`).
pub fn year_of(record: &SeriesRecord) -> Option<u16> {
    record
        .year
        .as_deref()
        .and_then(|year| year.trim().parse().ok())
        .or_else(|| record.first_aired.as_deref().and_then(prefix_year))
}

fn prefix_year(date: &str) -> Option<u16> {
    let date = date.trim();
    (date.len() >= 4)
        .then(|| date.get(0..4)?.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_comes_from_the_field_or_the_air_date() {
        let by_field: SeriesRecord = serde_json::from_value(serde_json::json!({
            "year": "2011", "firstAired": "1999-01-01"
        }))
        .unwrap();
        assert_eq!(year_of(&by_field), Some(2011));
        let by_date: SeriesRecord = serde_json::from_value(serde_json::json!({
            "year": null, "firstAired": "2011-04-17"
        }))
        .unwrap();
        assert_eq!(year_of(&by_date), Some(2011));
        assert_eq!(year_of(&SeriesRecord::default()), None);
    }

    #[test]
    fn the_envelope_reads_with_or_without_data() {
        let full: Envelope<LoginData> =
            serde_json::from_str(r#"{"status":"success","data":{"token":"TOKEN-TEST"}}"#).unwrap();
        assert_eq!(
            full.data.map(|data| data.token).as_deref(),
            Some("TOKEN-TEST")
        );
        let failed: Envelope<LoginData> =
            serde_json::from_str(r#"{"status":"failure","data":null}"#).unwrap();
        assert!(failed.data.is_none());
    }

    #[test]
    fn an_episode_page_reads_with_its_links() {
        let page: Paged<EpisodePage> = serde_json::from_str(
            r#"{"status":"success","data":{"episodes":[{"number":1,"seasonNumber":1}]},"links":{"next":2}}"#,
        )
        .unwrap();
        assert_eq!(page.links.next, Some(2));
        assert_eq!(page.data.unwrap().episodes[0].number, Some(1));
    }

    #[test]
    fn an_episode_page_accepts_null_episodes() {
        let page: Paged<EpisodePage> =
            serde_json::from_str(r#"{"status":"success","data":{"episodes":null}}"#).unwrap();
        assert!(page.data.unwrap().episodes.is_empty());
    }

    #[test]
    fn series_record_deserializes_character_portraits() {
        let rec: SeriesRecord = serde_json::from_value(serde_json::json!({
            "id": 78804,
            "name": "Peppa Pig",
            "characters": [
                {
                    "id": 10,
                    "name": "Daddy Pig",
                    "peopleId": 200,
                    "personName": "Richard Ridings",
                    "image": "https://artworks.thetvdb.com/banners/v4/character/10/primary.jpg",
                    "personImgURL": "https://artworks.thetvdb.com/banners/v4/actor/200/photo.jpg",
                    "peopleType": "Actor",
                    "sort": 1
                }
            ]
        }))
        .unwrap();
        assert_eq!(rec.characters.len(), 1);
        let c = &rec.characters[0];
        assert_eq!(c.name.as_deref(), Some("Daddy Pig"));
        assert_eq!(c.person_name.as_deref(), Some("Richard Ridings"));
        assert_eq!(
            c.image.as_deref(),
            Some("https://artworks.thetvdb.com/banners/v4/character/10/primary.jpg")
        );
        assert_eq!(
            c.person_img_url.as_deref(),
            Some("https://artworks.thetvdb.com/banners/v4/actor/200/photo.jpg")
        );
    }
}
