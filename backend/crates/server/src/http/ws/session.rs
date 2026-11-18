//! One WebSocket connection: reads client messages and bus events, sends one
//! batch per topic per tick, pings, and closes on shutdown.

use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::extract::ws::{close_code, CloseFrame, Message, WebSocket};
use flasharr_core::{
    app::events::{Envelope, EventBus},
    domain::CoreError,
};
use futures_util::{
    stream::{SplitSink, SplitStream},
    SinkExt, StreamExt,
};
use tokio::{
    sync::{
        broadcast::{
            self,
            error::{RecvError, TryRecvError},
        },
        mpsc,
    },
    time::{interval, interval_at, Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;

use super::{
    feed::Feed,
    protocol::{parse_topic, ClientMessage, ServerMessage},
    views::Views,
    WsSettings,
};
use crate::http::routes::searches::SearchRuns;
use crate::http::state::AppState;

/// Runs one connection until the client leaves, misses pings, or shutdown begins.
pub async fn run(
    socket: WebSocket,
    state: AppState,
    bus: Arc<EventBus>,
    runs: Arc<SearchRuns>,
    settings: WsSettings,
    shutdown: CancellationToken,
) -> Result<(), CoreError> {
    let (sink, stream) = socket.split();
    let (queue, outgoing) = mpsc::channel(settings.queue_capacity.max(1));
    let writer = write_loop(sink, outgoing, settings.write_timeout, shutdown.clone());
    let reader = read_loop(stream, queue, state, bus, runs, &settings, shutdown);
    tokio::join!(reader, writer);
    Ok(())
}

/// Why the read loop ended.
enum End {
    ClientLeft,
    Shutdown,
    MissedPings,
    BusClosed,
}

async fn read_loop(
    mut stream: SplitStream<WebSocket>,
    queue: mpsc::Sender<Message>,
    state: AppState,
    bus: Arc<EventBus>,
    runs: Arc<SearchRuns>,
    settings: &WsSettings,
    shutdown: CancellationToken,
) {
    let mut receiver = bus.receiver();
    let mut feed = Feed::new(bus);
    let mut views = Views::default();
    let mut tick = interval(settings.tick);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ping = interval_at(
        Instant::now() + settings.ping_interval,
        settings.ping_interval,
    );
    let mut unanswered: u32 = 0;
    let end = loop {
        tokio::select! {
            () = shutdown.cancelled() => break End::Shutdown,
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if handle_client(
                        &text,
                        &mut feed,
                        &mut views,
                        &state,
                        &runs,
                        &queue,
                        &mut unanswered,
                    )
                    .await
                    .is_err()
                    {
                        feed.lost_events();
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break End::ClientLeft,
                Some(Ok(_)) => {}
            },
            received = receiver.recv() => match received {
                Ok(envelope) => feed.on_event(envelope),
                Err(RecvError::Lagged(missed)) => {
                    tracing::debug!(missed, "websocket fell behind the event bus");
                    feed.lost_events();
                }
                Err(RecvError::Closed) => break End::BusClosed,
            },
            _ = tick.tick() => {
                drain(&mut receiver, &mut feed);
                // Refresh torrent views before flushing, so their delta frames
                // leave on the same tick as any event frames.
                if !views.is_empty() {
                    let syncs = state.torrent_syncs();
                    let health = instance_health(&syncs).await;
                    for frame in views.refresh(&syncs, &health).await {
                        if send(&queue, &frame).is_err() {
                            feed.lost_events();
                        }
                    }
                }
                flush(&mut feed, &queue);
            }
            _ = ping.tick() => {
                if unanswered >= settings.max_unanswered_pings {
                    break End::MissedPings;
                }
                unanswered += 1;
                if send(&queue, &ServerMessage::Ping).is_err() {
                    feed.lost_events();
                }
            }
        }
    };
    // Disconnect: remove subscriptions from any search runs so the grace rule can run.
    for topic in feed.subscriptions() {
        runs.unwatch(&topic);
    }
    let (code, reason) = match end {
        End::ClientLeft => return,
        End::Shutdown | End::BusClosed => (close_code::AWAY, "server shutting down"),
        End::MissedPings => (close_code::POLICY, "no answer to ping"),
    };
    let frame = CloseFrame {
        code,
        reason: reason.into(),
    };
    let _ = queue.try_send(Message::Close(Some(frame)));
}

/// Per-instance health and transfer info for the facets block, recomputed each
/// tick from the live mirrors.
async fn instance_health(
    syncs: &[Arc<flasharr_providers::qbittorrent::sync::QBitSync>],
) -> HashMap<String, crate::http::dto::torrents::InstanceHealthInfo> {
    let mut map = HashMap::new();
    for sync in syncs {
        let id = sync.client_id().await.to_string();
        let transfer = sync.transfer_info().await;
        map.insert(
            id,
            crate::http::dto::torrents::InstanceHealthInfo {
                healthy: transfer.is_some(),
                message: if transfer.is_some() {
                    String::new()
                } else {
                    "Not connected".to_owned()
                },
                dl_speed: transfer.as_ref().map(|t| t.dl_info_speed).unwrap_or(0),
                ul_speed: transfer.as_ref().map(|t| t.up_info_speed).unwrap_or(0),
                connection_status: transfer
                    .as_ref()
                    .map(|t| t.connection_status.clone())
                    .unwrap_or_default(),
            },
        );
    }
    map
}

/// Takes every event already waiting on the bus, so a burst published before
/// this tick goes out in this tick's frame instead of being split by the race
/// between the tick and the receiver. Capped so a flood cannot stall the loop.
fn drain(receiver: &mut broadcast::Receiver<Arc<Envelope>>, feed: &mut Feed) {
    for _ in 0..MAX_DRAIN {
        match receiver.try_recv() {
            Ok(envelope) => feed.on_event(envelope),
            Err(TryRecvError::Lagged(_)) => feed.lost_events(),
            Err(TryRecvError::Empty | TryRecvError::Closed) => return,
        }
    }
}

/// Sends this tick's frames. A full queue turns into `resync` next tick.
fn flush(feed: &mut Feed, queue: &mpsc::Sender<Message>) {
    for frame in feed.take_frames() {
        if send(queue, &frame).is_err() {
            feed.lost_events();
            return;
        }
    }
}

/// Most events taken from the bus in one drain.
const MAX_DRAIN: usize = 4096;

/// Applies one client message. `Err` means the outgoing queue was full.
async fn handle_client(
    text: &str,
    feed: &mut Feed,
    views: &mut Views,
    state: &AppState,
    runs: &Arc<SearchRuns>,
    queue: &mpsc::Sender<Message>,
    unanswered: &mut u32,
) -> Result<(), QueueFull> {
    let replies = match serde_json::from_str::<ClientMessage>(text) {
        Ok(ClientMessage::Subscribe { topic, after }) => match parse_topic(&topic) {
            Some(topic) => {
                // Recording the subscription here is what tells a running
                // search that somebody is watching it, so the no-subscriber
                // grace period does not cancel it (A-M3-6).
                if !feed.is_subscribed(&topic) {
                    runs.watch(&topic);
                }
                feed.subscribe(topic, after)
            }
            None => vec![error(format!("unknown topic {topic:?}"))],
        },
        Ok(ClientMessage::Unsubscribe { topic }) => {
            if feed.is_subscribed(&topic) {
                runs.unwatch(&topic);
            }
            feed.unsubscribe(&topic);
            Vec::new()
        }
        Ok(ClientMessage::View { topic, query, seq }) => {
            if parse_topic(&topic).is_none() {
                vec![error(format!("unknown topic {topic:?}"))]
            } else {
                let syncs = state.torrent_syncs();
                let health = instance_health(&syncs).await;
                match views.set(&syncs, &health, topic, *query, seq).await {
                    Some(frame) => vec![frame],
                    None => Vec::new(),
                }
            }
        }
        Ok(ClientMessage::Unview { topic }) => {
            views.remove(&topic);
            Vec::new()
        }
        Ok(ClientMessage::Pong) => {
            *unanswered = 0;
            Vec::new()
        }
        Err(_) => vec![error("message not understood".to_owned())],
    };
    replies.iter().try_for_each(|reply| send(queue, reply))
}

fn error(message: String) -> ServerMessage {
    ServerMessage::Error { message }
}

/// The outgoing queue is full: the socket is not keeping up.
struct QueueFull;

/// Queues a message without waiting.
fn send(queue: &mpsc::Sender<Message>, message: &ServerMessage) -> Result<(), QueueFull> {
    let Ok(text) = serde_json::to_string(message) else {
        tracing::error!("a websocket message could not be serialised");
        return Ok(());
    };
    queue.try_send(Message::Text(text)).map_err(|_| QueueFull)
}

/// Writes queued messages. Gives up on a client that stops reading: each write
/// has a timeout, and after shutdown begins there is a short grace period.
async fn write_loop(
    mut sink: SplitSink<WebSocket, Message>,
    mut outgoing: mpsc::Receiver<Message>,
    write_timeout: Duration,
    shutdown: CancellationToken,
) {
    let grace = async {
        shutdown.cancelled().await;
        tokio::time::sleep(SHUTDOWN_GRACE).await;
    };
    tokio::pin!(grace);
    loop {
        let message = tokio::select! {
            message = outgoing.recv() => message,
            () = &mut grace => break,
        };
        let Some(message) = message else { break };
        let is_close = matches!(message, Message::Close(_));
        let sent = tokio::select! {
            result = tokio::time::timeout(write_timeout, sink.send(message)) => {
                matches!(result, Ok(Ok(())))
            }
            () = &mut grace => false,
        };
        if !sent || is_close {
            break;
        }
    }
    let _ = tokio::time::timeout(write_timeout, sink.close()).await;
}

/// How long a socket may take to receive its close frame after shutdown begins.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);
