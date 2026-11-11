# 0003. Realtime transport

## Context
The legacy backend has five separate broadcast channels and a WebSocket over which the browser never sends anything (AUDIT R32). The user finds the current updates "spamming and not realtime" and chose WebSocket over the server-sent events the first version of this plan proposed (decision D2). What exactly causes the user's impression has not been identified; task M0-8 looks for it.

## Decision
One WebSocket per browser tab at `GET /api/ws`, carrying subscriptions and events only. The protocol is in ARCHITECTURE section 8: `subscribe`, `unsubscribe` and `view` from the client; batched delta frames, `resync` and pings from the server. Commands (grab, pause, delete, change a setting) stay on HTTP.

## Reasons
1. It is the user's choice.
2. The feed needs messages from the browser after all: subscribing and unsubscribing per topic, and the window of rows a torrent table is showing (M6). On one socket these are ordinary messages.
3. One connection per tab serves every topic, including each search session.

## Consequences
- **Authentication.** The browser sends cookies with the WebSocket handshake, so the session cookie is checked when the connection is upgraded. Because cookies are sent whichever site opened the socket, the server must also check the `Origin` header and refuse foreign origins.
- **Reconnecting is the client's job.** The standard defines no automatic reconnection. `lib/api/socket.ts` reconnects with backoff and resubscribes with the last sequence number per topic; the server replays or answers `resync`.
- **No polling from the browser.** After the first load of a list, every change arrives as an event. Frames are batched per tick per topic, never one frame per item and never a full list.
- **qBittorrent is still polled by the server.** Its Web API documents no push mechanism, so the adapter polls `sync/maindata` with the incremental `rid` and turns the deltas into events. The only push-like feature is the "run external program when a torrent finishes" preference, which fires on completion only; it is not used.
- A reverse proxy in front of Flasharr must pass WebSocket upgrades. The public-release documentation (M8-7) must say so.

## Checked against
- WHATWG WebSockets Standard (websockets.spec.whatwg.org, fetched 2026-11-11): the handshake request is created with credentials mode "include", and the standard says cookies are handled through Fetch. The word "reconnect" does not occur in it.
- RFC 6455 section 4.1, item 8: the handshake "MUST include a header field with the name Origin if the request is coming from a browser client".
- axum 0.7.9 source, `src/extract/ws.rs`: the `WebSocketUpgrade` extractor, `on_upgrade`, `max_message_size`.
- qBittorrent wiki, "WebUI API (qBittorrent 4.1)" (fetched 2026-11-11): `sync/maindata` takes `rid` and returns `full_update` when the given `rid` differs from the last reply; the page contains none of the words webhook, websocket, server-sent or long-poll; preferences `autorun_enabled` and `autorun_program` run a program "after torrent has finished downloading".
- Not checked: which qBittorrent version the user runs and whether its API differs from the 4.1 page; M4-2 checks the version at connect. The cookie and `Origin` checks at upgrade are proven by the tests of M1-7.
