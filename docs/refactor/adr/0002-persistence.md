# 0002. Persistence

## Context
The legacy backend uses SQLite through rusqlite with an r2d2 pool. Its problems: database calls run on async runtime threads (AUDIT R12: 41 synchronous call sites against 2 asynchronous ones in `api/`), and the schema is built by a 420-line `init` function with 46 `ALTER TABLE` statements (R13). The user accepted a fresh database; nothing is migrated from the current one.

## Decision
1. Keep SQLite, `rusqlite` 0.31 with the `bundled` feature, and an `r2d2` pool, as in the legacy backend.
2. All access goes through one helper, `Db::call(|conn| ...)`, which runs the closure on a blocking thread (`tokio::task::spawn_blocking`). Nothing else touches a connection.
3. Each connection is opened with WAL journal mode, `foreign_keys = ON` and a busy timeout.
4. Schema changes are numbered SQL files, `store/migrations/NNNN_name.sql`, embedded in the binary. A small hand-written migrator applies them in order, each in its own transaction, and records them in `schema_migrations (version, name, checksum, applied_at)`.
5. At start the migrator refuses to continue if the database holds a version the binary does not know, or if the checksum of an applied migration differs from the embedded file.

## Reasons
- A migrator of this kind is about a hundred lines and fully testable against a temporary database.
- Compared with `rusqlite_migration`: version 1.2.0 requires `rusqlite ^0.31.0` and the current 2.7.0 requires `^0.41.0`, so adopting it ties every rusqlite upgrade to that crate's releases.
- Compared with `refinery` 0.10.0: it supports several databases and brings more than is needed here.
- A `schema_migrations` table with names and checksums makes a half-upgraded or tampered database detectable, which matters for a public release.

## Consequences
- No `ALTER TABLE` outside a migration file. An applied migration file is never edited; a correction is a new file.
- Repositories map rows to domain types inside `store`; SQL does not leave the crate.
- A downgrade is not supported: an older binary refuses a newer database.

## Checked against
- crates.io API, 2026-11-11: `rusqlite_migration` 1.2.0 depends on `rusqlite ^0.31.0`; 2.7.0 on `^0.41.0`.
- `cargo info`, 2026-11-11: `rusqlite_migration` 2.7.0 (Apache-2.0), `refinery` 0.10.0 (MIT).
- Not checked: the features of `rusqlite_migration` and `refinery` beyond their version and dependency data. Their documentation was not read, because the decision does not depend on it.
