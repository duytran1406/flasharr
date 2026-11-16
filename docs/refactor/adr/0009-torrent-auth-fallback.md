# 0009. Torrent resolver authentication fallback

## Context

ARCHITECTURE §3 says an authentication error fails the step. M4-8 requires an invalid TorBox key to fall back to qBittorrent. The user chose fallback when an alternative torrent client exists.

## Decision

When an engine step resolving a torrent fails with `Auth` and the next plan step is an external client, publish an unhealthy resolver event, record the step failure, attempt remote cleanup, and advance to that step. This is capability-based, not tied to a provider name. If no external step follows, fail the acquisition and publish the unhealthy event. The event does not update the health monitor's stored last check; its next scheduled check remains authoritative. Authentication failures for other paths retain their existing behavior.

This exception resolves the M4-8 conflict; it does not change frozen ports or guarantee remote cleanup if the provider is unavailable.
