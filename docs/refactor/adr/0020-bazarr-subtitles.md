# 0020. Embedded Bazarr-lite subtitle provider port and sidecar service

## Context

Flasharr's Vietnamese & English media workflow (`0018`, `0019`) frequently acquires
high-bitrate 4K/1080p remuxes and WEB-DLs whose containers either already carry embedded
`vie`/`eng` subtitle streams (verified in `< 1 ms` by `domain::media_probe`, `KR2.4`) or
lack Vietnamese/English subtitles altogether. Running an external Python Bazarr container
adds a separate SQLite database, duplicate Sonarr/Radarr API polling loops, and blind
external subtitle downloads even when an MKV/MP4 file already contains embedded `vie`
tracks.

Under `0008`, adding a new port trait in `backend/crates/core/src/ports/` requires a
decision record documenting its contract and crate boundaries (`0001`).

## Decision

1. **`SubtitleProvider` port (`core/src/ports/subtitles.rs`).** External subtitle sources
   (`OpenSubtitles` REST v1, `Subdl`, and zero-key `Podnapisi`) implement a three-method
   async port:
   - `id(&self) -> &str`
   - `search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError>`
   - `download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError>`
   Configured plugin instances expose `Arc<dyn SubtitleProvider>` through
   `PluginInstance.extensions["subtitle_provider"]` (`0007`) without altering existing
   `PortKind` variants.
2. **ISO language normalization (`SubtitleLang`).** Language tags across containers,
   sidecar suffixes, and provider responses (`'vi'`, `'vie'`, `'viet'`, `'vn'`,
   `'vietnamese'`, `'vi-VN'`, and `'en'`, `'eng'`, `'english'`, `'en-US'`) normalize to
   canonical ISO-639-1 codes (`"vi"` and `"en"`).
3. **Embedded-first check before external network calls (`app/subtitles/service.rs`).**
   For each target language (default `["vi", "en"]`), `SubtitleService` inspects
   `MediaProbeReport::has_embedded_subtitle_lang(lang)` (from `CatalogFile.probed_json`,
   an explicit probe report, or on-disk `media_probe::probe_path`) and checks existing
   `<video_stem>.<lang>.<ext>` sidecars via `FileOps`. When `force == false`, already
   satisfied languages report `SubtitleSatisfied::AlreadyEmbedded` or `AlreadySidecar`
   with zero external provider queries.
4. **Deterministic release-match scorer (`app/subtitles/scorer.rs`).** Candidates are
   ranked purely in `flasharr-core`: exact file `hash_matched` (`+120`), matching
   `SxxExx` (`+80`, with a hard veto on mismatched season/episode or movie/episode
   cross-pollution), release group / source (`BluRay`, `WEB-DL`) / resolution token
   overlap (`+0..60`), format preference (`srt` / `ass`), `hearing_impaired` preference
   bonus/penalty, and `download_count` popularity tie-breaking.
5. **Payload validation, UTF-8 normalization & atomic sidecar placement.** Downloaded
   payloads must pass genuine cue checks (`-->` timestamp cues for SRT/VTT or
   `[Script Info]` + `[Events]`/`Dialogue:` for ASS/SSA), rejecting HTML error pages and
   binary archives with `ErrorClass::Invalid`. UTF-8/UTF-16 BOMs and CRLF line endings
   are normalized while preserving Vietnamese UTF-8 diacritics, staged off-runtime, placed
   at `<video_dir>/<video_stem>.<lang>.<ext>` via `FileOps` (`SidecarWriter`), and
   recorded against `library_subtitles` (`SubtitleCatalogStore`, `0019`).

## Reasons

- **Zero redundant network I/O or API quota burn:** Checking `MediaProbeReport` and
  on-disk sidecars first avoids hitting OpenSubtitles/Subdl rate limits when `vie`/`eng`
  tracks are already muxed in the container.
- **Single scoring & safety authority (`0001`, `0008`):** Keeping `SxxExx` hard-veto
  rules, release-token overlap scoring, and HTML/BOM sanitization in `flasharr-core`
  prevents provider adapters from duplicating parsing or writing HTML rate-limit pages as
  broken `.srt` files.

## Consequences

- Both automated post-import (`ensure_subtitles_for_file`) and interactive UI modal
  workflows (`search_candidates` + `download_candidate`) share one deterministic scorer,
  validator, and sidecar writer.
- `flasharr-core` retains zero HTTP or SQLite dependencies.

## Checked against

- `backend/crates/core/src/domain/media_probe/mod.rs`: `has_embedded_subtitle_lang`
  canonicalizes `vi`/`vie`/`vi-VN` and `en`/`eng`/`en-US`.
- `backend/crates/store/migrations/0006_embedded_arr.sql`: `library_subtitles` (`STRICT`
  table 15) matches `CatalogSubtitleRecord` fields and format constraints.
- `scripts/check-architecture.sh` and `cargo clippy -p flasharr-core --all-targets -- -D warnings`.
