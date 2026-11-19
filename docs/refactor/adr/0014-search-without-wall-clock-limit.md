# 0014 — Search fan-out has no practical wall-clock limit

**Status:** accepted, 2026-11-18. Supersedes the timing half of
`specs/search.md` rule 22 for the v2 code.

## Context

`FanoutConfig` bounded a search three ways: a 30 s overall deadline, a 20 s
per-source timeout, and 4 concurrent source calls. Those numbers come from
rule 22 of `specs/search.md`, which records them from the legacy
`api/smart_search/orchestrator.rs` and marks them **KEEP as an upper bound**.

While closing M4 on staging, the bound turned into a correctness problem:

- Prowlarr answers a search only after every enabled indexer has responded. On
  staging the same aggregate call took 9.9 s from one host and over 140 s from
  the Flasharr container, because one enabled indexer was slow to answer.
- Resolving an info hash for a hash-less Prowlarr result costs one HTTP
  request per unique result (a `301` header read, or a `.torrent` download).
  A 300-result search dedupes to roughly 100 items, so the enrichment phase
  alone can take longer than 20 s.
- When either bound fired, `run_source` was dropped mid-flight and **every
  result that source had already collected was discarded**. A slow indexer
  turned a search into zero rows. That is a quality loss, not a safety win.

## Decision

The fan-out keeps no wall-clock limit that can truncate results.

`FanoutConfig::default()` is now a runaway backstop, not a work limit:
`deadline` 3600 s, `source_timeout` 1800 s, `concurrency` 4, `cache_timeout`
120 s. The values exist only so a genuinely stuck future cannot hold a session
open forever; they are far above any real run.

The real protection against a dead endpoint is unchanged and stays per
request, not per search:

| Bound | Value | Where |
|---|---|---|
| Prowlarr HTTP request | 300 s | `providers/prowlarr/client.rs` `API_TIMEOUT` |
| Guarded fetch / redirect peek | 15 s | `providers/common/net_guard.rs` `FETCH_TIMEOUT` |
| Hash peek per item | 300 ms | `providers/prowlarr/source.rs` `PEEK_BOUND` |
| `.torrent` fetch per item | 10 s | `providers/prowlarr/source.rs` `FETCH_BOUND` |
| Fshare, TorBox, qBittorrent, arr calls | own timeouts | their own clients |

Additionally, a failed request no longer discards successful ones: a Prowlarr
lane or the aggregate query failing is logged and the results that did answer
are kept. If *every* call fails the source still reports an error, so a dead
Prowlarr is never disguised as an empty search.

## Why this is acceptable

The user stated the trade explicitly: "I dont care it takes 1 min or more, I
just care about the quality of result." A search that waits for a slow indexer
returns more releases than one that gives up. The failure mode this removes —
a slow indexer erasing a whole source's results — is silent and harms quality;
the failure mode it introduces — a slow search — is visible and harmless.

Rate limits are not at risk: concurrency is still 4 sources and 16 enrichment
requests, unchanged by this record.

## What follows

- `specs/search.md` rule 22's "upper bound" wording is superseded for timing.
  The spec is a record of the legacy behaviour; this ADR is the v2 decision.
- Tests that asserted the 2 s/1 s bounds still pass: they build their own
  `FanoutConfig` through `fast_config()` and never read `::default()`.
- A future limit, if one is ever wanted, belongs on the client (fail one slow
  indexer) rather than on the fan-out (discard everything a source found).

## Checked

`scripts/check-all.sh` green at `4e717aa`: clippy clean, 1222 Rust tests pass,
API types current, architecture guard ok. Staging on `4e717aa` returns 61–83
Prowlarr rows for a title the earlier 20 s bound reduced to zero.
