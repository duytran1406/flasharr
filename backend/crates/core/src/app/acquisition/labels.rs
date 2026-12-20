//! Names the pipeline gives things: the title shown before a file name is
//! known, the title once it is, and the download folder.

use crate::{
    domain::{
        acquisition::MAX_BATCH_ID_BYTES,
        ids::AcquisitionId,
        locator::{strip_torrent_suffix, Locator, TorrentSource},
        media::{MediaKind, MediaRef},
    },
    ports::DirectLink,
};

/// The title of an acquisition created from a link, until the host says what
/// the file is called. Never contains a path, query or credential.
pub fn default_title(locator: &Locator) -> String {
    match locator {
        Locator::HostedFile { url } => format!("File from {}", host_of(&url.redacted())),
        Locator::HostedFolder { url } => format!("Folder from {}", host_of(&url.redacted())),
        Locator::Torrent {
            source:
                TorrentSource::TorrentBytes {
                    filename: Some(name),
                    ..
                },
            ..
        } if !strip_torrent_suffix(&base_name(name)).is_empty() => {
            strip_torrent_suffix(&base_name(name)).to_owned()
        }
        Locator::Torrent {
            info_hash: Some(hash),
            ..
        } => format!("Torrent {}", short(hash.as_str())),
        Locator::Torrent {
            info_hash: None, ..
        } => "Torrent".to_owned(),
        Locator::DebridItem { provider, .. } => format!("Item on {provider}"),
    }
}

/// The title once the host has named the files: the first file, and how many
/// more there are.
pub fn title_for_links(links: &[DirectLink]) -> Option<String> {
    let first = links.first()?;
    let name = base_name(&first.file_name);
    Some(match links.len() {
        1 => name,
        more => format!("{name} (+{} more)", more - 1),
    })
}

/// The folder an acquisition's files are downloaded into, relative to the
/// download root. It depends on the id alone, so it is the same on every attempt
/// and a partial file from an earlier attempt is found again.
pub fn job_folder(id: &AcquisitionId) -> String {
    id.as_str().to_owned()
}

/// Derives a canonical `(batch_id, batch_name)` pair for a correlated title so
/// every title (or TMDB movie collection) groups into one top-level batch item:
/// - **TV Series**: `("media:tv:<tvdb>" | "media:tv-tmdb:<tmdb>" | "media:tv-title:<slug>", "<Series Title>")`
/// - **Movie Collection**: `("media:collection:<id>" | "media:collection-title:<slug>", "<Collection Name>")`
/// - **Standalone Movie**: `("media:movie:<tmdb>" | "media:movie-imdb:<imdb>" | "media:movie-title:<slug>", "<Movie Title> (<Year>)")`
pub fn canonical_title_batch(
    media: &MediaRef,
    collection: Option<(Option<u32>, Option<&str>)>,
) -> Option<(String, String)> {
    let title = media.title.trim();
    if title.is_empty() {
        return None;
    }

    match media.kind {
        MediaKind::Series => {
            let batch_id = if let Some(tvdb) = media.ids.tvdb.filter(|id| *id > 0) {
                format!("media:tv:{tvdb}")
            } else if let Some(tmdb) = media.ids.tmdb.filter(|id| *id > 0) {
                format!("media:tv-tmdb:{tmdb}")
            } else {
                let slug = slugify_batch_key(title, 96);
                if slug.is_empty() {
                    return None;
                }
                format!("media:tv-title:{slug}")
            };
            Some((bound_batch_id(batch_id), title.to_owned()))
        }
        MediaKind::Movie => {
            if let Some((collection_id, collection_name)) = collection {
                let clean_cname = collection_name.map(str::trim).filter(|s| !s.is_empty());
                let valid_cid = collection_id.filter(|id| *id > 0);
                if valid_cid.is_some() || clean_cname.is_some() {
                    let batch_id = if let Some(cid) = valid_cid {
                        format!("media:collection:{cid}")
                    } else {
                        let slug = slugify_batch_key(clean_cname.unwrap_or(title), 88);
                        if slug.is_empty() {
                            return None;
                        }
                        format!("media:collection-title:{slug}")
                    };
                    let batch_name = clean_cname
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("{title} Collection"));
                    return Some((bound_batch_id(batch_id), batch_name));
                }
            }

            let batch_id = if let Some(tmdb) = media.ids.tmdb.filter(|id| *id > 0) {
                format!("media:movie:{tmdb}")
            } else if let Some(imdb) = media
                .ids
                .imdb
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                format!("media:movie-imdb:{}", slugify_batch_key(imdb, 88))
            } else {
                let slug = slugify_batch_key(title, 88);
                if slug.is_empty() {
                    return None;
                }
                match media.year {
                    Some(year) if year > 0 => format!("media:movie-title:{slug}-{year}"),
                    _ => format!("media:movie-title:{slug}"),
                }
            };
            let batch_name = match media.year {
                Some(year) if year > 0 && !title.ends_with(&format!("({year})")) => {
                    format!("{title} ({year})")
                }
                _ => title.to_owned(),
            };
            Some((bound_batch_id(batch_id), batch_name))
        }
    }
}

fn slugify_batch_key(input: &str, max_len: usize) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                if out.len() + lower.len_utf8() <= max_len {
                    out.push(lower);
                }
            }
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() && out.len() < max_len {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= max_len {
            break;
        }
    }
    out.trim_matches('-').to_owned()
}

fn bound_batch_id(mut id: String) -> String {
    while id.len() > MAX_BATCH_ID_BYTES {
        id.pop();
    }
    id
}

fn base_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
}

fn host_of(redacted: &str) -> String {
    redacted
        .split_once("://")
        .map_or(redacted, |(_, rest)| rest)
        .split('/')
        .next()
        .filter(|host| !host.is_empty())
        .unwrap_or("a link")
        .to_owned()
}

fn short(hash: &str) -> &str {
    hash.get(..8).unwrap_or(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{info_hash::InfoHash, locator::SensitiveUrl, locator::TorrentSource};

    fn link(name: &str) -> DirectLink {
        DirectLink {
            url: SensitiveUrl::new("https://cdn.example/f?token=SECRET"),
            file_name: name.into(),
            size_bytes: None,
            expires_at: None,
            reusable: false,
            checksum: None,
        }
    }

    #[test]
    fn default_titles_never_carry_a_path_query_or_credential() {
        let file = Locator::HostedFile {
            url: SensitiveUrl::new("https://user:pw@www.host.example/file/ABC?token=SECRET"),
        };
        let title = default_title(&file);
        assert_eq!(title, "File from www.host.example");
        let folder = Locator::HostedFolder {
            url: SensitiveUrl::new("https://www.host.example/folder/ABC"),
        };
        assert_eq!(default_title(&folder), "Folder from www.host.example");
        let torrent = Locator::Torrent {
            info_hash: Some(InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x&tr=http://t/?passkey=K"),
            },
        };
        assert_eq!(default_title(&torrent), "Torrent 61626364");
    }

    #[test]
    fn a_title_comes_from_the_first_file_and_counts_the_rest() {
        assert_eq!(title_for_links(&[]), None);
        assert_eq!(
            title_for_links(&[link("Show/S01/E01.mkv")]).as_deref(),
            Some("E01.mkv")
        );
        assert_eq!(
            title_for_links(&[link("a.mkv"), link("b.mkv"), link("c.mkv")]).as_deref(),
            Some("a.mkv (+2 more)")
        );
    }

    #[test]
    fn the_folder_depends_only_on_the_id() {
        let id = AcquisitionId::new("0123abcd").unwrap();
        assert_eq!(job_folder(&id), "0123abcd");
    }

    #[test]
    fn canonical_title_batch_covers_series_collections_and_standalone_movies() {
        use crate::domain::media::ExternalIds;

        let series = MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(95396),
                tvdb: Some(371980),
                imdb: None,
            },
            title: "Severance".into(),
            year: Some(2022),
        };
        assert_eq!(
            canonical_title_batch(&series, None),
            Some(("media:tv:371980".into(), "Severance".into()))
        );

        let witch_part1 = MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(523849),
                tvdb: None,
                imdb: None,
            },
            title: "The Witch: Part 1 - The Subversion".into(),
            year: Some(2018),
        };
        assert_eq!(
            canonical_title_batch(
                &witch_part1,
                Some((Some(974787), Some("The Witch Collection")))
            ),
            Some((
                "media:collection:974787".into(),
                "The Witch Collection".into()
            ))
        );

        let standalone = MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(872585),
                tvdb: None,
                imdb: None,
            },
            title: "Oppenheimer".into(),
            year: Some(2023),
        };
        assert_eq!(
            canonical_title_batch(&standalone, None),
            Some(("media:movie:872585".into(), "Oppenheimer (2023)".into()))
        );
    }
}
