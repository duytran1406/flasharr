//! View-scoped torrent event stream (M6-4).
//!
//! A view is a filtered window over one `torrent:<instance>` topic that the
//! server recomputes from the provider mirrors every tick. The browser sends
//! `view { topic, query, seq }` to open it, new `view` messages to change the
//! query (no unsubscribe/resubscribe), and `unview { topic }` to close it.
//!
//! Each tick the session reads the current rows from the qBittorrent mirrors
//! (through `QBitSync::torrent_rows`), runs the query engine, diffs against
//! the last pushed state and pushes a delta frame. The browser never polls
//! HTTP for the list.

use std::collections::HashMap;
use std::sync::Arc;

use flasharr_core::app::torrents::Query as TorrentQuery;
use flasharr_providers::qbittorrent::sync::QBitSync;

use crate::http::dto::torrents::{
    FacetsDto, InstanceHealthInfo, TorrentListQuery, TorrentRowDto, ViewFrameDto,
};
use crate::http::ws::protocol::ServerMessage;

/// The views one socket has open, keyed by topic.
#[derive(Debug, Default)]
pub(super) struct Views {
    by_topic: HashMap<String, View>,
}

#[derive(Debug)]
struct View {
    topic: String,
    query: TorrentListQuery,
    seq: u64,
    /// Row keys last pushed; keyed by `instance:hash`.
    last_rows: HashMap<String, TorrentRowDto>,
    last_total: Option<usize>,
    /// Last facets as JSON text, for cheap equality checks. The facets struct
    /// is not `Eq`, but JSON-equal facets are the same frame for the client.
    last_facets_json: Option<String>,
}

impl Views {
    /// Registers or replaces a view and returns the initial reset frame. The
    /// frame is reset so the client replaces its window on first paint.
    pub(super) async fn set(
        &mut self,
        syncs: &[Arc<QBitSync>],
        instance_health: &HashMap<String, InstanceHealthInfo>,
        topic: String,
        query: TorrentListQuery,
        seq: u64,
    ) -> Option<ServerMessage> {
        let frame = compute_frame(FrameInputs {
            syncs,
            instance_health,
            topic: &topic,
            query: &query,
            reset: true,
            last_rows: None,
            last_total: None,
            last_facets_json: None,
        })
        .await;
        let last_rows = frame
            .data
            .changed
            .iter()
            .map(|row| (format!("{}:{}", row.instance_id, row.hash), row.clone()))
            .collect();
        let last_facets_json = frame
            .data
            .facets
            .as_ref()
            .and_then(|f| serde_json::to_string(f).ok());
        self.by_topic.insert(
            topic.clone(),
            View {
                topic: topic.clone(),
                query,
                seq,
                last_rows,
                last_total: frame.data.total,
                last_facets_json,
            },
        );
        Some(ServerMessage::TorrentView {
            topic,
            seq,
            data: frame.data,
        })
    }

    /// Drops a view silently. No frame is sent.
    pub(super) fn remove(&mut self, topic: &str) {
        self.by_topic.remove(topic);
    }

    /// Recomputes every view and returns the frames that differ from the last
    /// pushed state. A frame whose payload is empty is omitted — the client
    /// simply sees no traffic that tick, which is the desired behaviour.
    pub(super) async fn refresh(
        &mut self,
        syncs: &[Arc<QBitSync>],
        instance_health: &HashMap<String, InstanceHealthInfo>,
    ) -> Vec<ServerMessage> {
        let mut out = Vec::new();
        let topics: Vec<String> = self.by_topic.keys().cloned().collect();
        for topic in topics {
            let Some(view) = self.by_topic.get_mut(&topic) else {
                continue;
            };
            let frame = compute_frame(FrameInputs {
                syncs,
                instance_health,
                topic: &view.topic,
                query: &view.query,
                reset: false,
                last_rows: Some(&view.last_rows),
                last_total: view.last_total,
                last_facets_json: view.last_facets_json.as_deref(),
            })
            .await;
            if frame.data.changed.is_empty()
                && frame.data.removed.is_empty()
                && frame.data.facets.is_none()
                && frame.data.total.is_none()
            {
                continue;
            }
            // Update last-state.
            for row in &frame.data.changed {
                view.last_rows
                    .insert(format!("{}:{}", row.instance_id, row.hash), row.clone());
            }
            for key in &frame.data.removed {
                view.last_rows.remove(key);
            }
            if let Some(total) = frame.data.total {
                view.last_total = Some(total);
            }
            if let Some(facets) = frame.data.facets.as_ref() {
                view.last_facets_json = serde_json::to_string(facets).ok();
            }
            out.push(ServerMessage::TorrentView {
                topic: view.topic.clone(),
                seq: view.seq,
                data: frame.data,
            });
        }
        out
    }

    pub(super) fn is_empty(&self) -> bool {
        self.by_topic.is_empty()
    }
}

/// A `TorrentView` frame ready to send. Kept as its own struct so `refresh`
/// can decide whether the payload is a no-op before wrapping it.
struct Frame {
    data: ViewFrameDto,
}

/// Inputs for one view frame. Bundled so `compute_frame` stays under the
/// seven-argument clippy limit.
struct FrameInputs<'a> {
    syncs: &'a [Arc<QBitSync>],
    instance_health: &'a HashMap<String, InstanceHealthInfo>,
    topic: &'a str,
    query: &'a TorrentListQuery,
    reset: bool,
    last_rows: Option<&'a HashMap<String, TorrentRowDto>>,
    last_total: Option<usize>,
    last_facets_json: Option<&'a str>,
}

/// Builds one frame for a topic. `reset` is true for the first frame after
/// `view` or `resync`, false for tick deltas. When not reset, the `last_*`
/// fields drive the diff.
async fn compute_frame(inputs: FrameInputs<'_>) -> Frame {
    let FrameInputs {
        syncs,
        instance_health,
        topic,
        query,
        reset,
        last_rows,
        last_total,
        last_facets_json,
    } = inputs;
    let rows = rows_for_topic(syncs, topic).await;
    let Ok((filter, sort, offset, limit)) = query.clone().into_query() else {
        return Frame {
            data: ViewFrameDto {
                changed: Vec::new(),
                removed: Vec::new(),
                facets: None,
                total: None,
                reset: true,
            },
        };
    };
    let q = TorrentQuery {
        filter,
        sort,
        window: flasharr_core::app::torrents::Window { offset, limit },
    };
    let (page, facets, total) = q.apply(rows.into_iter());
    let page: Vec<TorrentRowDto> = page.into_iter().map(TorrentRowDto::from).collect();
    let facets_dto = FacetsDto::from_core(facets, instance_health);

    if reset {
        return Frame {
            data: ViewFrameDto {
                changed: page,
                removed: Vec::new(),
                facets: Some(facets_dto),
                total: Some(total),
                reset: true,
            },
        };
    }

    // Diff against the last pushed state.
    let last = last_rows.cloned().unwrap_or_default();
    let mut changed: Vec<TorrentRowDto> = Vec::new();
    let mut seen_keys = Vec::with_capacity(page.len());
    for row in &page {
        let key = format!("{}:{}", row.instance_id, row.hash);
        seen_keys.push(key.clone());
        if last.get(&key) != Some(row) {
            changed.push(row.clone());
        }
    }
    let removed: Vec<String> = last
        .keys()
        .filter(|key| !seen_keys.contains(key))
        .cloned()
        .collect();

    let facets_changed = match (
        last_facets_json,
        serde_json::to_string(&facets_dto).ok().as_deref(),
    ) {
        (Some(old), Some(new)) => old != new,
        (None, Some(_)) | (Some(_), None) => true,
        (None, None) => false,
    };
    let total_changed = last_total != Some(total);

    Frame {
        data: ViewFrameDto {
            changed,
            removed,
            facets: facets_changed.then_some(facets_dto),
            total: total_changed.then_some(total),
            reset: false,
        },
    }
}

/// Reads every torrent row of the instance named by `topic`. Empty when the
/// topic is not `torrent:<id>`, the registry has no such instance, or no
/// qBittorrent plugin is configured.
async fn rows_for_topic(
    syncs: &[Arc<QBitSync>],
    topic: &str,
) -> Vec<flasharr_core::app::torrents::TorrentRow> {
    let Some(instance) = topic.strip_prefix("torrent:") else {
        return Vec::new();
    };
    for sync in syncs {
        if sync.client_id().await.as_str() == instance {
            return sync.torrent_rows().await;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rows_for_topic_is_empty_when_no_syncs() {
        let rows = rows_for_topic(&[], "torrent:anything").await;
        assert!(rows.is_empty());
    }

    #[tokio::test]
    async fn rows_for_topic_ignores_non_torrent_topics() {
        let rows = rows_for_topic(&[], "acquisition").await;
        assert!(rows.is_empty());
    }
}
