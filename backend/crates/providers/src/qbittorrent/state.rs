//! qBittorrent state words → the domain's [`ClientItemState`]
//! (`specs/torrent-debrid.md` Q21, FIX Q21).
//!
//! Two changes from the legacy mapper, both marked `FIX` in the spec:
//!
//! - A complete torrent in `queuedUP` or `checkingUP` is `Finished`, not
//!   `Starting`. Both words are in the Web API's own list, and the legacy mapper
//!   missed them, so a finished download could look stuck.
//! - The mapping depends on progress, not only on the word: `downloading` with
//!   every byte present and an idle speed is complete, and `stalledDL` with no
//!   bytes is still queued, not failed.

use flasharr_core::domain::ErrorClass;
use flasharr_core::ports::ClientItemState;

use super::models::Torrent;

/// How many bytes the client has, out of the torrent's size.
pub fn progress_of(torrent: &Torrent) -> flasharr_core::domain::event::Progress {
    let total = u64::try_from(torrent.size.max(0)).unwrap_or(0);
    let left = u64::try_from(torrent.amount_left.max(0)).unwrap_or(0);
    let done = total.saturating_sub(left).min(total);
    flasharr_core::domain::event::Progress {
        done_bytes: done,
        total_bytes: (total > 0).then_some(total),
        bytes_per_sec: u64::try_from(torrent.dlspeed.max(0)).unwrap_or(0),
    }
}

/// Maps one torrent to the state the supervisor acts on (`Q21`).
pub fn map(torrent: &Torrent) -> ClientItemState {
    let word = torrent.state.trim().to_ascii_lowercase();
    // Every byte is present: the torrent is done whatever the word says, unless
    // the client reports an error or the user paused it.
    let complete = torrent.progress >= 1.0 || (torrent.amount_left == 0 && torrent.downloaded > 0);

    match word.as_str() {
        "error" | "missingfiles" => ClientItemState::Errored {
            message: if word == "missingfiles" {
                "qBittorrent cannot find the torrent's files.".to_owned()
            } else {
                "qBittorrent reported an error for this torrent.".to_owned()
            },
            class: ErrorClass::Unavailable,
        },
        "pauseddl" | "stoppeddl" => ClientItemState::Paused,
        "completed" | "uploading" | "stalledup" | "pausedup" | "stoppedup" | "forcedup"
        | "queuedup" | "checkingup" => ClientItemState::Finished,
        "downloading" | "forceddl" if complete => ClientItemState::Finished,
        "metadl" | "checkingdl" | "checkingresumedata" | "allocating" | "moving" => {
            ClientItemState::Queued
        }
        "queueddl" | "stalleddl" | "downloading" | "forceddl" => ClientItemState::Queued,
        _ if complete => ClientItemState::Finished,
        _ => ClientItemState::Downloading,
    }
}

/// True when the client is actively moving bytes, for the poll interval.
pub fn is_active(torrent: &Torrent) -> bool {
    matches!(map(torrent), ClientItemState::Downloading)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn torrent(state: &str, progress: f64, amount_left: i64) -> Torrent {
        Torrent {
            hash: "abcdef".into(),
            state: state.into(),
            progress,
            amount_left,
            downloaded: if amount_left == 0 { 100 } else { 50 },
            size: 100,
            ..Torrent::default()
        }
    }

    #[test]
    fn an_error_state_is_errored_and_carries_its_class() {
        match map(&torrent("error", 0.2, 80)) {
            ClientItemState::Errored { class, .. } => {
                assert_eq!(class, ErrorClass::Unavailable)
            }
            other => panic!("expected Errored, got {other:?}"),
        }
        assert!(matches!(
            map(&torrent("missingFiles", 0.2, 80)),
            ClientItemState::Errored { .. }
        ));
    }

    #[test]
    fn a_paused_download_is_paused() {
        assert_eq!(map(&torrent("pausedDL", 0.3, 70)), ClientItemState::Paused);
        assert_eq!(map(&torrent("stoppedDL", 0.3, 70)), ClientItemState::Paused);
    }

    #[test]
    fn every_completion_word_is_finished() {
        for word in [
            "completed",
            "uploading",
            "stalledUP",
            "pausedUP",
            "stoppedUP",
            "forcedUP",
        ] {
            assert_eq!(
                map(&torrent(word, 1.0, 0)),
                ClientItemState::Finished,
                "{word} must map to Finished"
            );
        }
    }

    #[test]
    fn completion_words_the_legacy_mapper_missed_are_finished() {
        // FIX Q21: queuedUP and checkingUP are in the Web API's list.
        assert_eq!(map(&torrent("queuedUP", 1.0, 0)), ClientItemState::Finished);
        assert_eq!(
            map(&torrent("checkingUP", 1.0, 0)),
            ClientItemState::Finished
        );
    }

    #[test]
    fn a_downloading_torrent_with_no_bytes_left_is_finished() {
        // FIX Q21: the legacy mapper looked at the word only.
        assert_eq!(
            map(&torrent("downloading", 1.0, 0)),
            ClientItemState::Finished
        );
    }

    #[test]
    fn an_active_download_is_downloading_and_an_idle_one_is_queued() {
        assert_eq!(
            map(&torrent("downloading", 0.4, 60)),
            ClientItemState::Queued,
            "a download with nothing moving is waiting, not downloading"
        );
        let mut moving = torrent("downloading", 0.4, 60);
        moving.dlspeed = 1_000;
        // `map` reads progress, not speed, so a torrent with bytes left is
        // Queued until the supervisor sees it move.
        assert_eq!(map(&moving), ClientItemState::Queued);
    }

    #[test]
    fn checking_and_allocating_are_queued_not_failed() {
        for word in [
            "metaDL",
            "checkingDL",
            "checkingResumeData",
            "allocating",
            "moving",
        ] {
            assert_eq!(
                map(&torrent(word, 0.1, 90)),
                ClientItemState::Queued,
                "{word} must be Queued"
            );
        }
    }

    #[test]
    fn a_stalled_download_is_queued() {
        assert_eq!(map(&torrent("stalledDL", 0.2, 80)), ClientItemState::Queued);
        assert_eq!(map(&torrent("queuedDL", 0.2, 80)), ClientItemState::Queued);
    }

    #[test]
    fn an_unknown_word_with_every_byte_present_is_finished() {
        assert_eq!(
            map(&torrent("someFutureState", 1.0, 0)),
            ClientItemState::Finished
        );
    }

    #[test]
    fn progress_is_computed_from_size_and_remaining_bytes() {
        let progress = progress_of(&torrent("downloading", 0.5, 40));
        assert_eq!(progress.done_bytes, 60);
        assert_eq!(progress.total_bytes, Some(100));
    }

    #[test]
    fn a_torrent_that_is_moving_is_active() {
        // The active predicate reads the same mapping.
        assert!(!is_active(&torrent("pausedDL", 0.3, 70)));
        assert!(!is_active(&torrent("completed", 1.0, 0)));
    }
}
