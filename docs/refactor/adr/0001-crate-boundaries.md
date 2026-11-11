# 0001. Crate boundaries

## Context
The legacy backend is one crate. Its HTTP layer, database, provider clients and download pipeline call each other freely: `sources::materialize_download` takes the whole application state and returns an HTTP status code (AUDIT R28), and nine files hold 45% of the code (R9). The user wants every functional domain to be modular and no "god files".

## Decision
One Cargo workspace in `backend/` with five crates:

| Crate | Holds | May depend on |
|---|---|---|
| `flasharr-core` | Domain types, ports (traits), application services | No HTTP, database or web framework crate |
| `flasharr-store` | SQLite pool, migrations, repositories | `core` |
| `flasharr-engine` | The internal HTTP downloader | `core` |
| `flasharr-providers` | One module per external system | `core` |
| `flasharr-server` | HTTP API, WebSocket feed, emulation, wiring; binary `flasharr` | all of the above |

Inside `providers`, a module for one external system does not import another's; shared helpers live in `providers/src/common/`. Nothing takes a "state of everything" parameter: a component receives exactly the ports it uses.

## Reasons
1. The compiler enforces the main boundary. `core` cannot call axum, reqwest or rusqlite because they are not among its dependencies.
2. App services can be tested against in-memory fakes of the ports, without a database or network.
3. A new debrid service, file host or search source is one new folder in `providers` and one registration line in `server`.

## Consequences
- Rules Cargo cannot express are checked by `scripts/check-architecture.sh`: file length, cross-provider imports, forbidden crates in `core/Cargo.toml`, references to the legacy backend.
- Function length (80 lines) and `unwrap`/`expect`/`panic` outside tests are denied by clippy through the workspace lints.
- Types that cross crates (domain types, errors) live in `core`. Provider-specific response types stay private to their module.

## Checked against
- Built and run on 2026-11-11: the workspace compiles, the guard's self-test passes (28 cases), and clippy rejected a 92-line function (`too_many_lines`, threshold 80 in `backend/clippy.toml`) and an `unwrap()` outside tests (`unwrap_used`).
