# 0004. API types for the frontend

## Context
The frontend has 121 `fetch(` sites and no API client; its types are written by hand and drift from the backend (AUDIT R18). The backend returns four different error shapes (R14).

## Decision
Request, response and WebSocket message types live in `server/src/http/dto/` and `server/src/http/ws/protocol.rs`. They derive `ts_rs::TS` with `#[ts(export)]`. Running the server crate's tests with `TS_RS_EXPORT_DIR` set writes one `.ts` file per type into `frontend/src/lib/api/generated/`. CI regenerates them and fails if `git diff` shows a change.

Rules for DTOs:
- A field of type `u64` or `i64` carries `#[ts(type = "number")]`. Without it ts-rs emits `bigint`, which does not match the number that JSON delivers.
- DTOs are separate from domain types. A handler converts; a domain type never derives `TS`.

## Reasons
- ts-rs is a derive on plain structs and adds no runtime code and no schema document.
- `specta` was the alternative; its current version is a release candidate (2.0.0-rc.28).
- Generating an OpenAPI document and TypeScript from that gives API documentation too, but adds a second generator and a schema to keep valid. It can be added later without changing the DTOs.

## Consequences
- This replaces the single file `types.gen.ts` named in earlier task text: the output is a directory, `frontend/src/lib/api/generated/`. It is under `lib/api/`, so the guard's `fetch(` rule already ignores it.
- `lib/api/client.ts` imports only from `generated/`. Hand-written types for API data are removed slice by slice.

## Checked against
- `cargo info ts-rs`, 2026-11-11: version 12.0.1, MIT, minimum Rust 1.78, https://docs.rs/ts-rs/12.0.1.
- A spike on 2026-11-11 with ts-rs 12.0.1 and rustc 1.99.1: a struct and an internally tagged enum with `#[ts(export)]`, `cargo test` with `TS_RS_EXPORT_DIR` set. It wrote `HealthResponse.ts` and `State.ts`; `Option<String>` became `string | null`; `u64` became `bigint`; `#[serde(tag = "kind", rename_all = "snake_case")]` became `{ "kind": "queued" } | { "kind": "failed", reason: string }`.
- `cargo info specta`, 2026-11-11: version 2.0.0-rc.28.
- Not checked: that `#[ts(type = "number")]` gives the intended output. Task M1-8 proves it with its first DTO.
