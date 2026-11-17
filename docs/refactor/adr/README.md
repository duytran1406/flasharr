# Decision records

Written in task M0-7 on 2026-11-11. Each record says what was decided, why, what follows from it, and what it was checked against. A claim that could not be checked is marked "not checked".

After M1-2 freezes the port signatures, a change to anything recorded here needs a new record that names the one it replaces.

| No. | Decision |
|---|---|
| [0001](0001-crate-boundaries.md) | Five crates and the rules between them |
| [0002](0002-persistence.md) | SQLite through rusqlite, one blocking helper, a hand-written migrator |
| [0003](0003-realtime-transport.md) | WebSocket for the realtime feed |
| [0004](0004-api-types.md) | TypeScript types generated from Rust with ts-rs |
| [0005](0005-api-conventions.md) | Error shape, list shape, auth rule, route naming |
| [0006](0006-settings-and-secrets.md) | Typed settings sections and encrypted secrets |
| [0007](0007-plugin-registry.md) | Plugin descriptors, configured instances, the registry |
| [0008](0008-ports.md) | Ports as frozen in M1-2, and how they differ from the sketch |
| [0009](0009-torrent-auth-fallback.md) | Torrent resolver authentication fallback |
| [0010](0010-library-read-methods.md) | Library read methods on `LibraryManager` (M5-5) |
| [0011](0011-raised-size-thresholds.md) | Raised size thresholds: 2000 lines per file, 400 per function |
| [0012](0012-prowlarr-ref-nzb-source.md) | A Prowlarr download reference as a third fake-NZB source |
| [0013](0013-library-write-methods.md) | Library write methods on `LibraryManager`, and a `LibraryAdmin` port |
| [0012](0012-prowlarr-ref-nzb-source.md) | A Prowlarr download reference as a third fake-NZB source |
| [0013](0013-library-write-methods.md) | Library write methods on `LibraryManager`, and a `LibraryAdmin` port |
