# 0010. Library read methods on `LibraryManager`

## Context
Task M5-5 adds `GET /api/library/{movies,series,series/:id,calendar}`. They read
the user's Sonarr and Radarr libraries, which means asking the manager for lists
and for one series' episodes. The port frozen in record 0008 has only
`lookup`, `request_import` and `import_status`, all of them about one import.
Record 0008 says adding methods to a frozen port needs its own record, so this
is that record.

The alternative — a second port (`LibraryReader`) — was rejected: every
implementation would implement both traits from one client, and the registry
would have to build and configure two objects from one settings section. The
split would exist only to avoid writing this record.

## Decision
`LibraryManager` gains four read methods. None of them writes anything, and
none of them changes an existing signature.

| Method | Returns | Why |
|---|---|---|
| `all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError>` | The whole library of that kind | `GET /api/library/movies` and `/series`. One method rather than two, so the router cannot ask the wrong manager for a kind |
| `episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError>` | Episodes of one series | `GET /api/library/series/:id`. Sonarr answers `GET /api/v3/episode?seriesId=`; Radarr has no episodes and returns an empty list |
| `calendar(&self, from: Timestamp, to: Timestamp) -> Result<Vec<LibraryEntry>, CoreError>` | Items airing in the window | `GET /api/library/calendar`. Sonarr and Radarr both answer `GET /api/v3/calendar` |
| `cache_ttl(&self) -> Duration` | How long a list may be held | The library is read on every page load; the spec asks for a short cache. The manager knows how expensive its own calls are, so the TTL belongs to it rather than to the caller |

New data structs in the same module:

- `LibraryEntry` — `library_id`, `kind`, `title`, `year`, `monitored`,
  `has_file`, `path`, and, for a series, `season_count` and
  `episode_file_count`; for a movie, `runtime_minutes`. Fields that do not apply
  to a kind are `None`.
- `LibraryEpisode` — `season`, `episode`, `title`, `air_date`,
  `has_file`.

Field additions to these structs later do not need another record, under the
same rule record 0008 sets for data structs.

## Consequences
- `FlasharrLibraryManager` in the plugin registry and `FakeLibraryManager` in
  `core/src/testing/` both implement the four methods. The fake answers from
  fields set by the test, like the rest of it.
- `kind` on `all` and the manager's own `kind()` must agree; a mismatch is an
  error, not an empty list, so a router bug cannot silently show an empty
  library.
- The library API is read-only. Adding a movie or series to Sonarr/Radarr is
  not part of M5 and has no method here.

## Checked against
- `specs/api-frontend-map.md` section 1.5, which lists the legacy
  `/api/arr/{library,series,movies,episodes,calendar}` routes this replaces.
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test -p flasharr-core` pass with the methods in place.
