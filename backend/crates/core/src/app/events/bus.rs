//! The bus itself.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::broadcast;

use super::ring::TopicRing;
use crate::domain::event::{DomainEvent, Topic};

/// One published event with its topic and sequence number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub topic: Topic,
    /// The topic as written on the wire ([`Topic::key`]).
    pub topic_key: String,
    /// Position in the topic, starting at 1.
    pub seq: u64,
    pub event: DomainEvent,
}

/// What a reconnecting subscriber gets for one topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replay {
    /// The events it missed, oldest first (possibly none), and the newest sequence number.
    Events {
        events: Vec<Arc<Envelope>>,
        latest: u64,
    },
    /// Some missed events are no longer kept: reload the topic's data over HTTP.
    Gap { latest: u64 },
}

/// Fan-out of domain events to subscribers, with a short per-topic history.
#[derive(Debug)]
pub struct EventBus {
    topics: Mutex<HashMap<String, TopicRing>>,
    sender: broadcast::Sender<Arc<Envelope>>,
    ring_capacity: usize,
}

impl EventBus {
    /// A bus keeping `ring_capacity` events per topic, whose live channel holds
    /// `channel_capacity` events before a slow receiver starts missing them.
    pub fn new(ring_capacity: usize, channel_capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(channel_capacity.max(1));
        Self {
            topics: Mutex::new(HashMap::new()),
            sender,
            ring_capacity,
        }
    }

    /// Publishes an event and returns its sequence number within the topic.
    ///
    /// Never blocks on subscribers: a receiver that falls behind is told so by
    /// the channel (`RecvError::Lagged`) and must resync.
    pub fn publish(&self, topic: Topic, event: DomainEvent) -> u64 {
        let topic_key = topic.key();
        let mut topics = self.topics.lock().unwrap_or_else(PoisonError::into_inner);
        let ring = topics
            .entry(topic_key.clone())
            .or_insert_with(|| TopicRing::new(self.ring_capacity));
        let seq = ring.next();
        let envelope = Arc::new(Envelope {
            topic,
            topic_key,
            seq,
            event,
        });
        ring.push(Arc::clone(&envelope));
        // Sending under the lock keeps the channel in sequence order per topic.
        // An error only means nobody is listening right now.
        let _ = self.sender.send(envelope);
        seq
    }

    /// A receiver of every event published from now on, on all topics.
    pub fn receiver(&self) -> broadcast::Receiver<Arc<Envelope>> {
        self.sender.subscribe()
    }

    /// The events of a topic after `after`, for a subscriber that reconnects.
    /// `None` asks only for the newest sequence number.
    pub fn replay(&self, topic_key: &str, after: Option<u64>) -> Replay {
        let topics = self.topics.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(ring) = topics.get(topic_key) else {
            return match after {
                None | Some(0) => Replay::Events {
                    events: Vec::new(),
                    latest: 0,
                },
                Some(_) => Replay::Gap { latest: 0 },
            };
        };
        let latest = ring.latest();
        match after {
            None => Replay::Events {
                events: Vec::new(),
                latest,
            },
            Some(after) => match ring.after(after) {
                Some(events) => Replay::Events { events, latest },
                None => Replay::Gap { latest },
            },
        }
    }

    /// Drops the history of a topic that will not be published to again, such as
    /// a finished search session. A later subscriber with an old sequence number
    /// gets a gap.
    pub fn forget(&self, topic_key: &str) {
        let mut topics = self.topics.lock().unwrap_or_else(PoisonError::into_inner);
        topics.remove(topic_key);
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::broadcast::error::RecvError;

    use super::*;
    use crate::domain::ids::{AcquisitionId, SearchId};

    fn settings(section: &str) -> DomainEvent {
        DomainEvent::SettingsChanged {
            section: section.to_owned(),
        }
    }

    fn removed(id: &str) -> DomainEvent {
        DomainEvent::AcquisitionRemoved {
            id: AcquisitionId::new(id).unwrap(),
        }
    }

    #[tokio::test]
    async fn sequence_numbers_are_per_topic_and_in_order() {
        let bus = EventBus::new(16, 16);
        let mut rx = bus.receiver();
        assert_eq!(bus.publish(Topic::Settings, settings("a")), 1);
        assert_eq!(bus.publish(Topic::Acquisition, removed("x")), 1);
        assert_eq!(bus.publish(Topic::Settings, settings("b")), 2);
        let got: Vec<(String, u64)> = (0..3)
            .map(|_| rx.try_recv().map(|e| (e.topic_key.clone(), e.seq)).unwrap())
            .collect();
        assert_eq!(
            got,
            vec![
                ("settings".into(), 1),
                ("acquisition".into(), 1),
                ("settings".into(), 2)
            ]
        );
    }

    #[test]
    fn replay_returns_what_was_missed() {
        let bus = EventBus::new(16, 16);
        for section in ["a", "b", "c"] {
            bus.publish(Topic::Settings, settings(section));
        }
        let Replay::Events { events, latest } = bus.replay("settings", Some(1)) else {
            panic!("expected events");
        };
        assert_eq!(latest, 3);
        assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(
            bus.replay("settings", Some(3)),
            Replay::Events {
                events: vec![],
                latest: 3
            }
        );
        assert_eq!(
            bus.replay("settings", None),
            Replay::Events {
                events: vec![],
                latest: 3
            }
        );
    }

    #[test]
    fn a_gap_is_reported_when_history_was_dropped() {
        let bus = EventBus::new(2, 16);
        for section in ["a", "b", "c", "d"] {
            bus.publish(Topic::Settings, settings(section));
        }
        // Kept: 3 and 4. Asking from 1 misses 2.
        assert_eq!(bus.replay("settings", Some(1)), Replay::Gap { latest: 4 });
        let Replay::Events { events, .. } = bus.replay("settings", Some(2)) else {
            panic!("expected events");
        };
        assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![3, 4]);
        // A number from the future (for example from before a server restart) is a gap too.
        assert_eq!(bus.replay("settings", Some(9)), Replay::Gap { latest: 4 });
    }

    #[test]
    fn unknown_and_forgotten_topics() {
        let bus = EventBus::new(4, 4);
        let search = Topic::Search {
            search: SearchId::new("s1").unwrap(),
        };
        assert_eq!(
            bus.replay("search:s1", None),
            Replay::Events {
                events: vec![],
                latest: 0
            }
        );
        bus.publish(search, settings("x"));
        bus.forget("search:s1");
        assert_eq!(bus.replay("search:s1", Some(1)), Replay::Gap { latest: 0 });
    }

    #[tokio::test]
    async fn a_slow_receiver_is_told_it_lagged_and_publishers_never_wait() {
        let bus = EventBus::new(4, 2);
        let mut slow = bus.receiver();
        for n in 0..10 {
            bus.publish(Topic::Settings, settings(&n.to_string()));
        }
        assert!(matches!(slow.recv().await, Err(RecvError::Lagged(_))));
    }

    #[test]
    fn publishing_without_receivers_is_fine() {
        let bus = EventBus::new(4, 4);
        assert_eq!(bus.publish(Topic::System, settings("x")), 1);
    }
}
