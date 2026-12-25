//! Builders shared by the tests of this module.

use super::config::PlacementConfig;
use crate::{
    app::settings::LibrarySettings,
    domain::{
        acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
    },
    ports::LinkKind,
};

pub const DOWNLOADS: &str = "/downloads";
pub const MOVIES: &str = "/media/Movies";
pub const SERIES: &str = "/media/TV";

/// A configuration with the usual roots and the given link kind.
pub fn config(kind: LinkKind) -> PlacementConfig {
    PlacementConfig {
        download_root: DOWNLOADS.into(),
        library: LibrarySettings {
            movies_root: MOVIES.into(),
            series_root: SERIES.into(),
            link_kind: kind,
            symlink_real_base: None,
            ..LibrarySettings::default()
        },
    }
}

pub fn media(kind: MediaKind, title: &str, year: Option<u16>) -> MediaRef {
    MediaRef {
        kind,
        ids: ExternalIds::default(),
        title: title.into(),
        year,
    }
}

/// A downloading acquisition with the given files, each a name and a size.
pub fn acquisition(
    id: &str,
    media: Option<MediaRef>,
    target: Option<Target>,
    files: &[(&str, u64)],
) -> Acquisition {
    let engine = Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("fshare-1").unwrap(),
        transport: Transport::Http,
    };
    Acquisition {
        id: AcquisitionId::new(id).unwrap(),
        origin: Origin::Ui,
        title: "Release".into(),
        media,
        target,
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/ABC"),
        },
        state: AcquisitionState::Placing,
        progress: None,
        files: files
            .iter()
            .map(|(name, size)| AcquisitionFile {
                name: (*name).into(),
                size_bytes: Some(*size),
                placed_path: None,
                tracking: None,
            })
            .collect(),
        plan: Plan::new(vec![engine]).unwrap(),
        error: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
        batch_id: None,
        batch_name: None,
    }
}
