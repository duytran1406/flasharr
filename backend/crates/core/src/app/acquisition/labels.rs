//! Names the pipeline gives things: the title shown before a file name is
//! known, the title once it is, and the download folder.

use crate::{
    domain::{ids::AcquisitionId, locator::Locator},
    ports::DirectLink,
};

/// The title of an acquisition created from a link, until the host says what
/// the file is called. Never contains a path, query or credential.
pub fn default_title(locator: &Locator) -> String {
    match locator {
        Locator::HostedFile { url } => format!("File from {}", host_of(&url.redacted())),
        Locator::HostedFolder { url } => format!("Folder from {}", host_of(&url.redacted())),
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
}
