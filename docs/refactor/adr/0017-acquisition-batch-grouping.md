# 0017. Batch grouping on acquisitions

## Status

Accepted.

## Context

The recovery frontend renders the downloads page batch-first: one row per
batch (a season pack request, a Smart Grab of ten episodes), expandable into
its member downloads grouped by season. `BatchSummary` carries 17 fields
(per-state counters, aggregate size/progress/speed) and is patched live as
member tasks change state.

`DownloadTask` carries `batch_id: string|null` and `batch_name: string|null`.
A bulk action — Smart Grab, a season grab, a collection grab — generates one
`crypto.randomUUID()` client-side and sends it with every member request.
The legacy backend merely stored the two fields and returned them.

The v2 `Acquisition` domain type has no equivalent: an audit of
`domain/acquisition.rs`, `dto/acquisitions.rs` and
`store/migrations/0002_acquisitions.sql` shows no `batch_id`, `group_id`,
`request_id` or bundle concept anywhere.

The user's decision for M9 is to **preserve the batch UI**. Two options were
weighed:

- **Client-side heuristic grouping** — infer batches from origin, title
  prefix and `created_at` proximity. Rejected: it mis-groups two grabs of
  adjacent episodes issued minutes apart, it cannot survive a page boundary,
  and a batch whose members span two pages renders as two rows.
- **Server-side `batch_id`** — one nullable column, carried through create
  and returned on read. Chosen.

## Decision

### 1. `Acquisition` gains an optional batch identity

```rust
pub struct Acquisition {
    // … existing fields
    /// Groups acquisitions created by one bulk request. `None` for a single
    /// title grabbed on its own.
    pub batch_id: Option<String>,
    /// Display name of the batch, as the client named it at create time.
    pub batch_name: Option<String>,
}
```

`batch_id` is opaque to the server: it is a client-generated string, stored
verbatim, never parsed, never used for authorization. Length is bounded at
128 bytes; longer values are refused with `invalid`.

### 2. Migration `0009_acquisition_batches.sql`

```sql
ALTER TABLE acquisitions ADD COLUMN batch_id TEXT;
ALTER TABLE acquisitions ADD COLUMN batch_name TEXT;
CREATE INDEX idx_acquisitions_batch ON acquisitions(batch_id)
    WHERE batch_id IS NOT NULL;
```

Additive and nullable, so rows written before this migration read back with
`None` — no backfill.

### 3. Create paths accept the batch identity

`CreateAcquisitionRequest` and the grab request gain:

```json
{ "url": "…", "batch_id": "…", "batch_name": "Breaking Bad S01" }
```

Both are optional and independent of each other. `batch_name` without
`batch_id` is refused (`invalid`: a name with nothing to name).

The grab endpoint `POST /api/searches/:id/grab` accepts the same two fields
so a single search result can join an existing batch.

### 4. `AcquisitionDto` returns them

`AcquisitionDto` gains `batch_id: Option<String>` and
`batch_name: Option<String>`.

### 5. List filter gains `batch`

`GET /api/acquisitions?batch=<id>` narrows to one batch. Absent means all
rows. This is what the expanded batch row fetches; it replaces the legacy
`/api/downloads/batch/:id/items`.

### 6. The frontend groups; the server never does

There is no `/api/acquisitions/batches` endpoint. The downloads store loads
acquisitions (cursor-paged), groups them by `batch_id` in a pure function,
derives the per-state counters and aggregate metrics that `BatchSummary`
carries, and paginates the resulting **batch** list client-side.

Editing the page size therefore re-partitions a list already in memory
rather than issuing a second server query. The ceiling is stated in the
store: past ~2000 acquisitions the page should move back to server-side
pagination over batches, which would need a dedicated endpoint.

## Consequences

### Positive

- The batch UI renders the same shapes as recovery with no heuristics.
- A batch survives a page boundary and a reconnect, because the id is on the
  row rather than inferred from order.
- The column is inert for single-title grabs, so nothing about the plain
  downloads flow changes.

### Negative

- One migration and one nullable column pair on the hot table.
- Clients that never set `batch_id` see a flat list, which is the correct
  rendering for them.

### Neutral

- `BatchSummary`'s counter fields are computed client-side from member rows,
  so a live patch touches the derived summary rather than a server row.
- Deleting a batch is N single deletes or one batch action, not a new route.

## Test plan

1. Store test: a migration adds both columns and an existing row reads back
   with `None` for each.
2. Repo test: `insert` persists `batch_id`/`batch_name`; `list` filters by
   `batch`.
3. Domain test: `batch_name` without `batch_id` is refused.
4. Server test: `POST /api/acquisitions` with both fields returns them on the
   created DTO; `GET /api/acquisitions?batch=x` returns only that batch.
5. Frontend unit test: the pure grouping function turns a flat list into
   batches with correct counters and leaves ungrouped rows standalone.
