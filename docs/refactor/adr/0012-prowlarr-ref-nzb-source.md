# 0012. Prowlarr reference as a third fake-NZB source kind

## Context
B-EMU-NEW-1: Prowlarr returns `infoHash: null` on ~100% of results, because
its indexers are Newznab-style and expose only a download URL. The fake-NZB
format (spec E42–E44) had only two source kinds — `fshare_url` and
`torrent_info_hash` — so hash-less candidates were dropped in `item_of` and
Sonarr/Radarr saw empty feeds.

An earlier fix probed up to 8 candidates concurrently at search time.
Probing proved unreliable (peek timeouts, stampede) and was capped at 8 of
40 results, so most candidates were still dropped.

The correct fix is lazy resolution: emit the candidate with its opaque
reference at search time, and resolve it at grab time (the download endpoint
/ SABnzbd addfile), not at search time — one `.torrent` fetch per grab
through the existing `fetch_torrent` guarded path.

## Decision
- `NzbSource::ProwlarrRef(String)` is added as a third source kind. The
  string is the 32-hex reference from `DownloadRefs`.
- `item_of` in `search.rs` emits a torrent candidate with `info_hash: None`
  as a `prowlarr_ref=` link instead of dropping it.
- The download endpoint (`/newznab/api/download?prowlarr_ref=…`) encodes the
  reference into the NZB.
- The SABnzbd addfile handler decodes it and calls
  `ProwlarrResolver::resolve()` to fetch the `.torrent` and get the real
  `InfoHash` before creating the acquisition. One fetch per grab, no probe
  stampede.
- The resolver is exposed through the plugin registry's `extensions` map
  (`ProwlarrResolver`, key `"prowlarr-resolver"`).

## What does not change
The E42–E44 format is extended, not replaced: `fshare_url` and
`torrent_info_hash` are unchanged. Existing code paths (Fshare, hash-bearing
torrents, Stremio, debrid) are untouched. The `fill_missing_hashes` probe
machinery is removed. The `prowlarr_ref` meta is additive.

## Consequences
- Prowlarr candidates without an info hash now reach the feed.
- The hash is resolved once per grab instead of once per search (cheaper).
- The grab path gains one Prowlarr API call. If the `.torrent` fetch fails at
  grab time, the acquisition fails with a clear error — the candidate is
  never queued with a missing hash.
- `ProwlarrResolver` is registered in `PluginInstance::extensions` under key
  `"prowlarr-resolver"`.

## Checked against
- `cargo test -p flasharr-server --lib emulation::newznab` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Staging feed returns items for `t=tvsearch&tvdbid=462838` after the fix.
