//! What one socket has subscribed to and what it still has to receive.
//!
//! No I/O here: the session loop feeds it client messages and bus events and
//! sends what [`Feed::take_frames`] returns once per tick.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

use flasharr_core::app::events::{Envelope, EventBus, Replay};

use super::protocol::{EventItem, ServerMessage};
use crate::http::dto::EventDto;

/// Events of one topic waiting for the next tick, newest per item.
#[derive(Debug, Default)]
struct Pending {
    by_item: HashMap<String, Arc<Envelope>>,
}

/// Subscriptions and undelivered events of one socket.
#[derive(Debug)]
pub(super) struct Feed {
    bus: Arc<EventBus>,
    /// Subscribed topics and the newest sequence number this socket has, or was
    /// told to reload past. Live events at or below it are not sent again.
    subscribed: HashMap<String, u64>,
    pending: BTreeMap<String, Pending>,
    resync: BTreeSet<String>,
}

impl Feed {
    pub(super) fn new(bus: Arc<EventBus>) -> Self {
        Self {
            bus,
            subscribed: HashMap::new(),
            pending: BTreeMap::new(),
            resync: BTreeSet::new(),
        }
    }

    /// Starts or restarts a subscription. Returns what to send at once.
    pub(super) fn subscribe(&mut self, topic: String, after: Option<u64>) -> Vec<ServerMessage> {
        self.pending.remove(&topic);
        self.resync.remove(&topic);
        match self.bus.replay(&topic, after) {
            Replay::Events { events, latest } => {
                self.subscribed.insert(topic.clone(), latest);
                let mut out = vec![ServerMessage::Subscribed {
                    topic: topic.clone(),
                    latest,
                }];
                if !events.is_empty() {
                    out.push(events_frame(topic, latest, coalesce(events)));
                }
                out
            }
            Replay::Gap { latest } => {
                self.subscribed.insert(topic.clone(), latest);
                vec![
                    ServerMessage::Subscribed {
                        topic: topic.clone(),
                        latest,
                    },
                    ServerMessage::Resync { topic },
                ]
            }
        }
    }

    pub(super) fn unsubscribe(&mut self, topic: &str) {
        self.subscribed.remove(topic);
        self.pending.remove(topic);
        self.resync.remove(topic);
    }

    /// Queues a live event if this socket wants it and does not have it yet.
    pub(super) fn on_event(&mut self, envelope: Arc<Envelope>) {
        let Some(known) = self.subscribed.get_mut(&envelope.topic_key) else {
            return;
        };
        if envelope.seq <= *known || self.resync.contains(&envelope.topic_key) {
            return;
        }
        *known = envelope.seq;
        let item = batching_key(&envelope);
        self.pending
            .entry(envelope.topic_key.clone())
            .or_default()
            .by_item
            .insert(item, envelope);
    }

    /// The socket missed events (the bus receiver lagged, or the outgoing queue
    /// was full): every subscribed topic must be reloaded.
    pub(super) fn lost_events(&mut self) {
        self.pending.clear();
        self.resync.extend(self.subscribed.keys().cloned());
    }

    /// Everything to send this tick: resyncs first, then one `events` frame per
    /// topic. A topic is resynced from the newest sequence number published so far.
    pub(super) fn take_frames(&mut self) -> Vec<ServerMessage> {
        let mut out = Vec::new();
        for topic in std::mem::take(&mut self.resync) {
            if let Some(known) = self.subscribed.get_mut(&topic) {
                *known = latest_of(&self.bus, &topic);
                out.push(ServerMessage::Resync { topic });
            }
        }
        for (topic, pending) in std::mem::take(&mut self.pending) {
            let events: Vec<Arc<Envelope>> = pending.by_item.into_values().collect();
            let latest = events.iter().map(|e| e.seq).max().unwrap_or(0);
            out.push(events_frame(topic, latest, sorted(events)));
        }
        out
    }

    /// Whether the socket is subscribed to `topic`.
    pub(super) fn is_subscribed(&self, topic: &str) -> bool {
        self.subscribed.contains_key(topic)
    }

    /// The topics this socket is subscribed to.
    pub(super) fn subscriptions(&self) -> Vec<String> {
        self.subscribed.keys().cloned().collect()
    }
}

fn latest_of(bus: &EventBus, topic: &str) -> u64 {
    match bus.replay(topic, None) {
        Replay::Events { latest, .. } | Replay::Gap { latest } => latest,
    }
}

/// Keeps the newest event per item, oldest first.
fn coalesce(events: Vec<Arc<Envelope>>) -> Vec<Arc<Envelope>> {
    let mut by_item: HashMap<String, Arc<Envelope>> = HashMap::new();
    for envelope in events {
        by_item.insert(batching_key(&envelope), envelope);
    }
    sorted(by_item.into_values().collect())
}

/// Search batches are additive deltas, not replaceable snapshots.
fn batching_key(envelope: &Envelope) -> String {
    use flasharr_core::domain::event::DomainEvent;
    match &envelope.event {
        DomainEvent::SearchCandidates { .. } | DomainEvent::SearchCacheUpdated { .. } => {
            format!("delta:{}", envelope.seq)
        }
        event => event.item_key(),
    }
}

fn sorted(mut events: Vec<Arc<Envelope>>) -> Vec<Arc<Envelope>> {
    events.sort_by_key(|envelope| envelope.seq);
    events
}

fn events_frame(topic: String, latest: u64, events: Vec<Arc<Envelope>>) -> ServerMessage {
    let items = events
        .iter()
        .map(|envelope| EventItem {
            seq: envelope.seq,
            event: EventDto::from(&envelope.event),
        })
        .collect();
    ServerMessage::Events {
        topic,
        latest,
        items,
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::{
        acquisition::AcquisitionState,
        event::{DomainEvent, Topic},
        ids::AcquisitionId,
    };

    use super::*;

    fn changed(id: &str, state: AcquisitionState) -> DomainEvent {
        DomainEvent::AcquisitionChanged {
            id: AcquisitionId::new(id).unwrap(),
            state,
            progress: None,
            step_index: 0,
            step_total: 1,
            files: Vec::new(),
            fallback_reason: None,
        }
    }

    /// Publishes and hands the envelope to the feed, as the session loop does.
    fn publish(bus: &EventBus, feed: &mut Feed, rx: &mut Receiver, event: DomainEvent) {
        bus.publish(Topic::Acquisition, event);
        feed.on_event(rx.try_recv().unwrap());
    }

    type Receiver = tokio::sync::broadcast::Receiver<Arc<Envelope>>;

    fn items_of(frame: &ServerMessage) -> Vec<u64> {
        match frame {
            ServerMessage::Events { items, .. } => items.iter().map(|item| item.seq).collect(),
            other => panic!("expected events, got {other:?}"),
        }
    }

    #[test]
    fn search_delta_batches_survive_live_ticks_and_replay() {
        use flasharr_core::domain::ids::{SearchId, SourceId};
        let bus = Arc::new(EventBus::new(64, 64));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        let search = SearchId::new("season").unwrap();
        let topic = Topic::Search {
            search: search.clone(),
        };
        feed.subscribe(topic.key(), Some(0));
        for _ in 0..2 {
            bus.publish(
                topic.clone(),
                DomainEvent::SearchCandidates {
                    search: search.clone(),
                    source: SourceId::new("addon").unwrap(),
                    rows: Vec::new(),
                    placements: Vec::new(),
                },
            );
            feed.on_event(rx.try_recv().unwrap());
            bus.publish(
                topic.clone(),
                DomainEvent::SearchCacheUpdated {
                    search: search.clone(),
                    updates: Vec::new(),
                },
            );
            feed.on_event(rx.try_recv().unwrap());
        }
        let frames = feed.take_frames();
        assert_eq!(frames.len(), 1);
        assert_eq!(items_of(&frames[0]), vec![1, 2, 3, 4]);
        let replay = feed.subscribe(topic.key(), Some(0));
        assert_eq!(items_of(&replay[1]), vec![1, 2, 3, 4]);
    }

    #[test]
    fn many_changes_in_one_tick_become_one_frame_with_the_newest_per_item() {
        let bus = Arc::new(EventBus::new(256, 256));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        feed.subscribe("acquisition".into(), None);
        for n in 0..100 {
            let id = format!("a{}", n % 10);
            publish(
                &bus,
                &mut feed,
                &mut rx,
                changed(&id, AcquisitionState::Downloading),
            );
        }
        let frames = feed.take_frames();
        assert_eq!(frames.len(), 1);
        assert_eq!(items_of(&frames[0]), (91..=100).collect::<Vec<_>>());
        let ServerMessage::Events { latest, .. } = &frames[0] else {
            panic!("expected events");
        };
        assert_eq!(*latest, 100);
        assert!(feed.take_frames().is_empty(), "nothing is sent twice");
    }

    #[test]
    fn collection_metadata_invalidation_shares_acquisition_feed_without_losing_progress() {
        let bus = Arc::new(EventBus::new(16, 16));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        feed.subscribe("acquisition".into(), None);
        publish(
            &bus,
            &mut feed,
            &mut rx,
            changed("a1", AcquisitionState::Downloading),
        );
        publish(
            &bus,
            &mut feed,
            &mut rx,
            DomainEvent::SettingsChanged {
                section: "library_collections".into(),
            },
        );
        let frames = feed.take_frames();
        assert_eq!(frames.len(), 1);
        assert_eq!(items_of(&frames[0]), vec![1, 2]);
        let serialized = serde_json::to_value(&frames[0]).unwrap();
        assert!(serialized.to_string().contains("library_collections"));
    }

    #[test]
    fn unsubscribed_topics_are_ignored() {
        let bus = Arc::new(EventBus::new(16, 16));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        feed.subscribe("settings".into(), None);
        publish(
            &bus,
            &mut feed,
            &mut rx,
            changed("a1", AcquisitionState::Queued),
        );
        assert!(feed.take_frames().is_empty());
    }

    #[test]
    fn a_resubscribe_replays_what_was_missed_and_live_duplicates_are_dropped() {
        let bus = Arc::new(EventBus::new(16, 16));
        let mut rx = bus.receiver();
        for id in ["a1", "a2", "a3"] {
            bus.publish(Topic::Acquisition, changed(id, AcquisitionState::Queued));
        }
        let mut feed = Feed::new(Arc::clone(&bus));
        let out = feed.subscribe("acquisition".into(), Some(1));
        assert_eq!(
            out[0],
            ServerMessage::Subscribed {
                topic: "acquisition".into(),
                latest: 3
            }
        );
        assert_eq!(items_of(&out[1]), vec![2, 3]);
        // The same three events were also on the live receiver: none is sent again.
        while let Ok(envelope) = rx.try_recv() {
            feed.on_event(envelope);
        }
        assert!(feed.take_frames().is_empty());
    }

    #[test]
    fn a_gap_answers_resync_and_lost_events_resync_every_topic() {
        let bus = Arc::new(EventBus::new(2, 16));
        for id in ["a1", "a2", "a3", "a4"] {
            bus.publish(Topic::Acquisition, changed(id, AcquisitionState::Queued));
        }
        let mut feed = Feed::new(Arc::clone(&bus));
        let out = feed.subscribe("acquisition".into(), Some(1));
        assert_eq!(
            out[1],
            ServerMessage::Resync {
                topic: "acquisition".into()
            }
        );
        feed.subscribe("settings".into(), None);
        let mut rx = bus.receiver();
        publish(
            &bus,
            &mut feed,
            &mut rx,
            changed("a5", AcquisitionState::Queued),
        );
        feed.lost_events();
        let frames = feed.take_frames();
        assert_eq!(
            frames,
            vec![
                ServerMessage::Resync {
                    topic: "acquisition".into()
                },
                ServerMessage::Resync {
                    topic: "settings".into()
                },
            ]
        );
        // After the resync, a new event is delivered normally.
        publish(
            &bus,
            &mut feed,
            &mut rx,
            changed("a6", AcquisitionState::Queued),
        );
        assert_eq!(items_of(&feed.take_frames()[0]), vec![6]);
    }

    #[test]
    fn unsubscribe_drops_pending_events() {
        let bus = Arc::new(EventBus::new(16, 16));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        feed.subscribe("acquisition".into(), None);
        publish(
            &bus,
            &mut feed,
            &mut rx,
            changed("a1", AcquisitionState::Queued),
        );
        feed.unsubscribe("acquisition");
        assert!(!feed.is_subscribed("acquisition"));
        assert!(feed.take_frames().is_empty());
    }

    #[test]
    fn dubbing_topic_coalesces_by_job_and_replays() {
        let bus = Arc::new(EventBus::new(16, 16));
        let mut rx = bus.receiver();
        let mut feed = Feed::new(Arc::clone(&bus));
        feed.subscribe("dubbing".into(), Some(0));
        for bps in [1000u16, 5000u16] {
            bus.publish(
                Topic::Dubbing,
                DomainEvent::DubbingEvent {
                    event_type: "job.synthesizing".into(),
                    batch_id: Some("b1".into()),
                    job_id: Some("j1".into()),
                    status: Some("synthesizing".into()),
                    progress_bps: Some(bps),
                    label: Some("S03E01".into()),
                    message: None,
                    error: None,
                    payload_json: "{}".into(),
                },
            );
            feed.on_event(rx.try_recv().unwrap());
        }
        let frames = feed.take_frames();
        assert_eq!(frames.len(), 1);
        assert_eq!(items_of(&frames[0]), vec![2]);
        let replay = feed.subscribe("dubbing".into(), Some(0));
        assert_eq!(items_of(&replay[1]), vec![2]);
    }
}
