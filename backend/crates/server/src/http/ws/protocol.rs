//! Messages on the WebSocket (ARCHITECTURE section 8, `adr/0003`).
//!
//! Every message is one JSON text frame, tagged by `type`. The socket carries
//! subscriptions and events only; commands stay on HTTP.

use flasharr_core::domain::{
    event::Topic,
    ids::{ClientId, SearchId},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::http::dto::{
    torrents::{TorrentListQuery, ViewFrameDto},
    EventDto,
};

/// What the browser sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ClientMessage {
    /// Start receiving a topic. With `after`, the server first sends what was
    /// published after that sequence number, or `resync` if it no longer can.
    Subscribe {
        topic: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional, type = "number")]
        after: Option<u64>,
    },
    /// Stop receiving a topic.
    Unsubscribe { topic: String },
    /// Register or replace a filtered view over a topic's data. The server
    /// recomputes the window on every tick and pushes only rows inside it.
    View {
        topic: String,
        /// Boxed: the query is much larger than the other message payloads;
        /// boxing keeps every variant small.
        #[ts(type = "TorrentListQuery")]
        query: Box<TorrentListQuery>,
        #[serde(default)]
        #[ts(type = "number")]
        seq: u64,
    },
    /// Drop a previously registered view.
    Unview { topic: String },
    /// The answer to `ping`.
    Pong,
}

/// One event within an `events` frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EventItem {
    /// Position in the topic.
    #[ts(type = "number")]
    pub seq: u64,
    pub event: EventDto,
}

/// What the server sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ServerMessage {
    /// The subscription is active. `latest` is the newest sequence number of the
    /// topic; keep it to resubscribe after a reconnect.
    Subscribed {
        topic: String,
        #[ts(type = "number")]
        latest: u64,
    },
    /// Everything that changed in one topic during one tick, oldest first, with
    /// only the newest event per item.
    Events {
        topic: String,
        #[ts(type = "number")]
        latest: u64,
        items: Vec<EventItem>,
    },
    /// Events of this topic were missed: reload its data over HTTP.
    Resync { topic: String },
    /// A filtered view over a topic's data changed. Carries only the rows
    /// inside the client's current window plus updated facets/total.
    TorrentView {
        topic: String,
        #[ts(type = "number")]
        seq: u64,
        data: ViewFrameDto,
    },
    /// Answer with `pong`. Two unanswered pings close the socket.
    Ping,
    /// The last client message was not understood. The socket stays open.
    Error { message: String },
}

/// The canonical key of a topic name sent by a client, or `None` when it is not
/// a topic this server publishes.
///
/// Torrent topics carry the plugin-qualified client id (`qbittorrent:<id>`),
/// which itself contains a colon. We split on the *first* colon to get the
/// namespace, then treat everything after it as the client id.
pub fn parse_topic(name: &str) -> Option<String> {
    let topic = match name.split_once(':') {
        None => match name {
            "acquisition" => Topic::Acquisition,
            "settings" => Topic::Settings,
            "provider" => Topic::Provider,
            "system" => Topic::System,
            _ => return None,
        },
        Some(("torrent", client)) => Topic::Torrent {
            // `client` is e.g. `qbittorrent:578934c1…`; the full string is a
            // valid ClientId (colons are allowed by the constructor).
            ClientId::new(client).ok()?,
        },
        Some(("search", search)) => Topic::Search {
            search: SearchId::new(search).ok()?,
        },
        Some(_) => return None,
    };
    let key = topic.key();
    (key == name).then_some(key)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn client_messages_parse_from_their_wire_form() {
        let subscribe: ClientMessage = serde_json::from_value(
            json!({"type": "subscribe", "topic": "acquisition", "after": 4}),
        )
        .unwrap();
        assert_eq!(
            subscribe,
            ClientMessage::Subscribe {
                topic: "acquisition".into(),
                after: Some(4)
            }
        );
        let fresh: ClientMessage =
            serde_json::from_value(json!({"type": "subscribe", "topic": "settings"})).unwrap();
        assert_eq!(
            fresh,
            ClientMessage::Subscribe {
                topic: "settings".into(),
                after: None
            }
        );
        let pong: ClientMessage = serde_json::from_value(json!({"type": "pong"})).unwrap();
        assert_eq!(pong, ClientMessage::Pong);
        assert!(serde_json::from_value::<ClientMessage>(json!({"type": "view"})).is_err());
    }

    #[test]
    fn server_messages_are_tagged_by_type() {
        let resync = serde_json::to_value(ServerMessage::Resync {
            topic: "acquisition".into(),
        })
        .unwrap();
        assert_eq!(resync, json!({"type": "resync", "topic": "acquisition"}));
        assert_eq!(
            serde_json::to_value(ServerMessage::Ping).unwrap(),
            json!({"type": "ping"})
        );
    }

    #[test]
    fn only_known_topics_are_accepted() {
        for good in [
            "acquisition",
            "settings",
            "provider",
            "system",
            "torrent:qbit-main",
            "search:s1",
        ] {
            assert_eq!(parse_topic(good).as_deref(), Some(good));
        }
        for bad in [
            "",
            "Acquisition",
            "torrent",
            "torrent:",
            "torrent: ",
            "search:",
            "downloads",
            "other:x",
        ] {
            assert_eq!(parse_topic(bad), None, "{bad:?}");
        }
    }
}
