# Flasharr WebSocket Protocol (`/api/ws`)

Specification for Flasharr Final Form's multiplexed, sequence-numbered realtime delta protocol (`ADR-0003`), implemented in `backend/crates/server/src/http/ws/` and `frontend/src/lib/api/socket.ts`.

---

## 1. Design Principles

1. **Single Socket per Tab:** The frontend opens at most **one** WebSocket connection (`ws://<host>:8484/api/ws` or `wss://<host>:8484/api/ws`) via the reference-counted `realtime()` singleton in `frontend/src/lib/api/socket.ts`.
2. **Subscriptions & Deltas Only:** The WebSocket carries topic subscriptions, heartbeats, and server-to-client delta events. All mutations and commands go over HTTP REST (`/api/*`).
3. **Zero Polling:** After a store's initial HTTP snapshot load, all live state updates arrive over `/api/ws`. Stores never run background `setInterval` or window-focus polling loops; an HTTP reload occurs only if the server explicitly emits a `resync` frame for that topic.
4. **Tick-Coalesced Batches:** Live events are drained and flushed once every **`500 ms`** (`WsSettings::tick`), sending at most one `events` frame per topic per tick with only the newest state per item (while preserving every additive search delta batch).
5. **Exact Sequence Replay:** Every event in a topic carries a monotonically increasing `seq: u64`. Reconnecting clients pass `after: lastSeq` on `subscribe` so missed events are replayed from the `EventBus` ring buffer without refetching over HTTP.

---

## 2. Handshake, Authentication & Limits

- **Endpoint:** `GET /api/ws` (HTTP `Upgrade: websocket`)
- **Authentication (`require_session`):** `/api/ws` sits behind the standard session layer (`backend/crates/server/src/http/auth_layer.rs`). Depending on `FLASHARR_AUTH_MODE`:
  - `builtin`: requires a valid `flasharr_session` cookie (sent automatically by browsers) or header API key (`X-Api-Key` / `Authorization: Bearer` for programmatic clients).
  - `trusted_proxy`: requires a CIDR-verified reverse-proxy identity header (`Remote-User` or `FLASHARR_PROXY_USER_HEADER`) from a peer matching `FLASHARR_TRUSTED_PROXIES`.
  - `hybrid`: accepts any of the three.
  - Unauthenticated upgrade requests are rejected with `401 Unauthorized` (`{"error": {"code": "session_required", ...}}`) before the WebSocket handshake completes.
- **Origin Verification (`origin_allowed`):** When an `Origin` header is present (all browser handshakes), its host authority must match the request's `Host` header or one of the configured `FLASHARR_CORS_ORIGINS`. Foreign origins are rejected with `403 Forbidden` (`forbidden`).
- **Connection Limits (`WsSettings` defaults):**
  - Maximum client frame size: **`16 KiB`** (`16,384` bytes)
  - Batch flush tick: **`500 ms`**
  - Server heartbeat (`ping`) interval: **`15 s`**
  - Maximum unanswered pings before disconnect: **`2`** (closes with WebSocket code `1008 Policy Violation`, `"no answer to ping"`)
  - Outbound per-socket queue capacity: **`64` frames** (overflow triggers automatic topic `resync` instead of blocking or dropping silently)
  - Per-frame write timeout: **`10 s`**
  - Graceful server shutdown: supervised by `TaskSupervisor` (`"websocket"` task), sends close code `1001 Away` (`"server shutting down"`) with a `1 s` drain window.

---

## 3. Topics

Clients multiplex any combination of the following canonical topics over the single connection (`parse_topic` in `ws/protocol.rs`):

| Topic | Purpose | Emitted `EventDto` Kinds |
| --- | --- | --- |
| `acquisition` | Lifecycle transitions, sliding-window transfer progress, fallback step reasons, and deletions for HTTP & BitTorrent acquisitions | `acquisition_changed`, `acquisition_removed` |
| `search:<id>` | Streaming multi-indexer search results and TorBox debrid cache updates for session `<id>` (subscribing also registers a live watcher in `SearchRuns` so the session is not cancelled by the no-subscriber grace rule) | `search_source_started`, `search_candidates`, `search_source_finished`, `search_source_failed`, `search_cache_updated`, `search_done` |
| `settings` | Notifications whenever `general`, `downloads`, or `library` settings change | `settings_changed` |
| `provider` | Live health-check transitions for configured plugin instances | `provider_status_changed` |
| `system` | Reserved system-level broadcast topic | *(system events)* |

Subscribing to an unknown topic name does not drop the socket; the server replies with `{"type": "error", "message": "unknown topic \"...\""}`.

---

## 4. Client → Server Frames (`ClientMessage`)

Every client frame is a UTF-8 JSON object tagged by `"type"` (`snake_case`). TypeScript binding: `frontend/src/lib/api/generated/ClientMessage.ts`.

### `subscribe`

Subscribes to a topic.

- **Fresh subscription** (no `after`): starts streaming events published after the current head sequence number.
- **Replay subscription** (`after: <u64>`): asks the server to immediately replay buffered events with `seq > after` (or emit `resync` if `after` has aged out of the `EventBus` ring buffer). For `search:<id>`, the frontend initializes `after: 0` so candidates published between `POST /api/searches` and the `subscribe` frame are replayed in full.

```json
{ "type": "subscribe", "topic": "acquisition" }
```

```json
{ "type": "subscribe", "topic": "acquisition", "after": 128 }
```

```json
{ "type": "subscribe", "topic": "search:srch_01JXYZ", "after": 0 }
```

### `unsubscribe`

Stops receiving events for `topic` and clears any pending queued updates for that topic on this socket.

```json
{ "type": "unsubscribe", "topic": "search:srch_01JXYZ" }
```

### `pong`

Heartbeat response to a server `ping` frame. Resets the connection's unanswered-ping counter to `0`.

```json
{ "type": "pong" }
```

---

## 5. Server → Client Frames (`ServerMessage`)

Every server frame is a UTF-8 JSON object tagged by `"type"` (`snake_case`). TypeScript binding: `frontend/src/lib/api/generated/ServerMessage.ts`.

### `subscribed`

Confirms that `topic` is active and reports the topic's current head sequence number (`latest`). If `after` was supplied and buffered events exist, an `events` frame (or `resync` frame on a ring-buffer gap) immediately follows.

```json
{
  "type": "subscribed",
  "topic": "acquisition",
  "latest": 128
}
```

### `events`

Delivers all changes recorded on `topic` during the last `500 ms` tick (or during initial `after` replay), ordered oldest `seq` first.

- Within a tick, rapid updates to the same entity (for example, multiple byte-progress updates on acquisition `acq_1`) are coalesced so only the **newest** `EventItem` per entity is sent.
- Search delta events (`search_candidates` and `search_cache_updated`) use unique `delta:<seq>` batching keys so additive batches from different indexers are never overwritten within a tick.

```json
{
  "type": "events",
  "topic": "acquisition",
  "latest": 130,
  "items": [
    {
      "seq": 129,
      "event": {
        "kind": "acquisition_changed",
        "id": "acq_01J9ABCDEF",
        "state": "downloading",
        "progress": {
          "done_bytes": 2500000000,
          "total_bytes": 10000000000,
          "bytes_per_sec": 83886080
        },
        "step_index": 0,
        "step_total": 2,
        "fallback_reason": null
      }
    },
    {
      "seq": 130,
      "event": {
        "kind": "acquisition_removed",
        "id": "acq_01J9000OLD"
      }
    }
  ]
}
```

### `resync`

Indicates that one or more events on `topic` could not be replayed or delivered (the `after` cursor fell behind the `EventBus` ring buffer, the broadcast receiver lagged under a burst, or the per-socket outbound queue filled up).

Upon receiving `resync`, the client resets `lastSeq` for `topic` and performs **one** HTTP GET reload for that slice's state, while continuing to receive subsequent live events.

```json
{
  "type": "resync",
  "topic": "acquisition"
}
```

### `ping`

Sent every `15 s`. Clients must reply with `{"type": "pong"}`.

```json
{ "type": "ping" }
```

### `error`

Sent when a client frame is invalid JSON or names an unknown topic. The connection remains open.

```json
{
  "type": "error",
  "message": "unknown topic \"legacy\""
}
```

---

## 6. Event Payload Schemas (`EventDto`)

Each element in `items` has shape `{ "seq": number, "event": EventDto }`, where `event` is tagged by `"kind"` (`frontend/src/lib/api/generated/EventDto.ts`).

### Topic `acquisition`

- **`acquisition_changed`**
  ```json
  {
    "kind": "acquisition_changed",
    "id": "acq_01J9ABCDEF",
    "state": "downloading",
    "progress": {
      "done_bytes": 524288000,
      "total_bytes": 1048576000,
      "bytes_per_sec": 52428800
    },
    "step_index": 1,
    "step_total": 2,
    "fallback_reason": "TorBox cache miss; falling back to native BitTorrent"
  }
  ```
  Valid `state` values (`AcquisitionStateDto`): `"queued"`, `"resolving"`, `"downloading"`, `"placing"`, `"importing"`, `"completed"`, `"paused"`, `"waiting"`, `"failed"`, `"cancelled"`. URLs and magnets in `fallback_reason` are credential-scrubbed.
- **`acquisition_removed`**
  ```json
  { "kind": "acquisition_removed", "id": "acq_01J9ABCDEF" }
  ```

### Topic `settings`

- **`settings_changed`**
  ```json
  { "kind": "settings_changed", "section": "downloads" }
  ```

### Topic `provider`

- **`provider_status_changed`**
  ```json
  {
    "kind": "provider_status_changed",
    "instance": "inst_fshare_vip",
    "healthy": true,
    "message": "VIP account active"
  }
  ```

### Topic `search:<id>`

- **`search_source_started`**
  ```json
  {
    "kind": "search_source_started",
    "search": "srch_01JXYZ",
    "source": "fshare-catalog",
    "label": "Fshare Catalog"
  }
  ```
- **`search_candidates`**
  ```json
  {
    "kind": "search_candidates",
    "search": "srch_01JXYZ",
    "source": "nyaa",
    "rows": [
      {
        "id": "grp_1",
        "name": "Sousou.no.Frieren.S01E01.1080p.WEB-DL.HEVC.mkv",
        "coverage": { "kind": "episodes", "season": 1, "episodes": [1] },
        "quality": 800,
        "size_bytes": 1450000000,
        "seeders": 142,
        "cache": { "kind": "cached", "provider": "torbox" },
        "candidates": ["cand_1"],
        "sources": ["nyaa"]
      }
    ],
    "placements": [
      { "index": 0, "candidate": "cand_1" }
    ]
  }
  ```
- **`search_cache_updated`**
  ```json
  {
    "kind": "search_cache_updated",
    "search": "srch_01JXYZ",
    "updates": [
      { "candidate": "cand_1", "cache": { "kind": "cached", "provider": "torbox" } }
    ]
  }
  ```
- **`search_source_finished`**
  ```json
  { "kind": "search_source_finished", "search": "srch_01JXYZ", "source": "nyaa", "count": 18 }
  ```
- **`search_source_failed`**
  ```json
  { "kind": "search_source_failed", "search": "srch_01JXYZ", "source": "torznab-1", "message": "upstream timed out" }
  ```
- **`search_done`**
  ```json
  { "kind": "search_done", "search": "srch_01JXYZ", "total": 47 }
  ```

---

## 7. Frontend Client Architecture (`frontend/src/lib/api/socket.ts`)

`RealtimeSocket` (`realtime()`) is the sole WebSocket gateway in the Svelte 5 frontend (enforced by architecture guard rails and Vitest `noPolling` suites):

- **Lazy Reference-Counted Lifecycle:** Calling `realtime().subscribe(topic, { onEvents, onResync })` opens the socket on the first active topic subscription and returns an `unsubscribe()` disposer. When the last subscriber across the tab releases its handle, the client sends `unsubscribe` and cleanly closes the socket (`1000 Normal Closure`).
- **Infinite Capped Exponential Backoff:** If the socket drops while at least one topic has subscribers, `RealtimeSocket` transitions to `'waiting'` and reconnects with backoff starting at **`1,000 ms`**, doubling up to **`30,000 ms`**, without ever giving up (`B-RT-08`). On reconnect, every active topic automatically re-sends `{"type": "subscribe", "topic", "after": lastSeq}`.
- **Deduplication & Silent Console:** The client filters out any `item.seq <= lastSeq` and never writes debug noise to `console.*` (`B-RT-07`).
