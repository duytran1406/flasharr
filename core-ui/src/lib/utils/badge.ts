import type { BadgeAppearance, BadgeTone, BadgeVariant } from '../components/Badge.svelte';

/**
 * Closed semantic descriptor for any `<Badge>` in Flasharr.
 * Every displayed badge should come from one of the domain resolvers below
 * so identical meanings always share identical tone, label, and dot semantics.
 */
export interface BadgeSpec {
  tone: BadgeTone;
  label: string;
  dot?: boolean;
  appearance?: BadgeAppearance;
}

function norm(value: string | null | undefined): string {
  return (value ?? '').trim().toLowerCase().replace(/[\s-]+/g, '_');
}

function fallbackLabel(value: string | null | undefined, fallback: string): string {
  const cleaned = (value ?? '').trim();
  return cleaned ? cleaned.toUpperCase() : fallback;
}

/** 1. Download queue & batch states (`DOWNLOADING`, `QUEUED`, `PAUSED`, `MIXED`, ...). */
export function downloadStatusBadge(state: string | null | undefined): BadgeSpec {
  switch (norm(state)) {
    case 'downloading':
      return { tone: 'primary', label: 'DOWNLOADING', dot: true };
    case 'starting':
      return { tone: 'primary', label: 'STARTING', dot: true };
    case 'queued':
      return { tone: 'info', label: 'QUEUED' };
    case 'waiting':
      return { tone: 'info', label: 'WAITING' };
    case 'paused':
      return { tone: 'warning', label: 'PAUSED' };
    case 'mixed':
      return { tone: 'accent', label: 'MIXED' };
    case 'completed':
    case 'complete':
      return { tone: 'success', label: 'COMPLETED' };
    case 'failed':
      return { tone: 'danger', label: 'FAILED', dot: true };
    case 'cancelled':
    case 'canceled':
      return { tone: 'neutral', label: 'CANCELLED' };
    case 'skipped':
      return { tone: 'neutral', label: 'SKIPPED' };
    default:
      return { tone: 'neutral', label: fallbackLabel(state, 'UNKNOWN') };
  }
}

/** 2. Acquisition / input source (`FSHARE`, `DEBRID`, `TB INSTANT`, `TORRENT`, `MIXED`, ...). */
export function sourceBadge(
  source: string | null | undefined,
  opts?: { instant?: boolean },
): BadgeSpec {
  switch (norm(source)) {
    case 'fshare':
      return { tone: 'primary', label: 'FSHARE' };
    case 'debrid':
    case 'torbox':
    case 'debrid_http':
    case 'torbox_debrid':
      return { tone: 'success', label: opts?.instant ? 'TB INSTANT' : 'DEBRID' };
    case 'torrent':
    case 'p2p':
    case 'bittorrent':
      return { tone: 'warning', label: 'TORRENT' };
    case 'hls_stream':
    case 'hls':
      return { tone: 'accent', label: 'HLS STREAM' };
    case 'stream':
    case 'direct_stream':
      return { tone: 'info', label: 'STREAM' };
    case 'http':
    case 'direct':
    case 'direct_http':
      return { tone: 'info', label: 'DIRECT' };
    case 'mixed':
      return { tone: 'accent', label: 'MIXED' };
    case 'flasharr':
      return { tone: 'primary', label: 'FLASHARR' };
    case 'manual':
      return { tone: 'neutral', label: 'MANUAL' };
    default:
      return { tone: 'neutral', label: fallbackLabel(source, 'OTHER') };
  }
}

/** 3. Library availability & Arr lifecycle states (`ON DISK`, `MISSING`, `CUTOFF UNMET`, ...). */
export function libraryStatusBadge(status: string | null | undefined): BadgeSpec {
  switch (norm(status)) {
    case 'on_disk':
    case 'ondisk':
      return { tone: 'success', label: 'ON DISK' };
    case 'owned':
      return { tone: 'success', label: 'OWNED' };
    case 'complete':
    case 'completed':
      return { tone: 'success', label: 'COMPLETE' };
    case 'cutoff_met':
      return { tone: 'success', label: 'CUTOFF MET' };
    case 'imported':
      return { tone: 'success', label: 'IMPORTED' };
    case 'missing':
      return { tone: 'warning', label: 'MISSING' };
    case 'cutoff_unmet':
      return { tone: 'warning', label: 'CUTOFF UNMET' };
    case 'upgrade':
      return { tone: 'warning', label: 'UPGRADE' };
    case 'monitored':
      return { tone: 'primary', label: 'MONITORED' };
    case 'tracked':
      return { tone: 'primary', label: 'TRACKED' };
    case 'grabbed':
      return { tone: 'primary', label: 'GRABBED' };
    case 'unaired':
      return { tone: 'neutral', label: 'UNAIRED' };
    case 'unmonitored':
      return { tone: 'neutral', label: 'UNMONITORED' };
    case 'idle':
      return { tone: 'neutral', label: 'IDLE' };
    case 'deleted':
      return { tone: 'neutral', label: 'DELETED' };
    case 'blocklisted':
      return { tone: 'danger', label: 'BLOCKLISTED' };
    case 'rejected':
      return { tone: 'danger', label: 'REJECTED' };
    case 'failed':
      return { tone: 'danger', label: 'FAILED' };
    case 'error':
      return { tone: 'danger', label: 'ERROR' };
    default:
      return { tone: 'neutral', label: fallbackLabel(status, 'UNKNOWN') };
  }
}

/** 4. Dubarr pipeline & VietDub status states. */
export function dubbingStatusBadge(status: string | null | undefined): BadgeSpec {
  switch (norm(status)) {
    case 'completed':
      return { tone: 'success', label: 'COMPLETED' };
    case 'done':
      return { tone: 'success', label: 'DONE' };
    case 'published':
      return { tone: 'success', label: 'PUBLISHED' };
    case 'vietdub_mkv':
      return { tone: 'success', label: 'VIETDUB MKV' };
    case 'vietdub_mka':
      return { tone: 'success', label: 'VIETDUB MKA' };
    case 'running':
      return { tone: 'primary', label: 'RUNNING', dot: true };
    case 'active':
      return { tone: 'primary', label: 'ACTIVE', dot: true };
    case 'dubbing':
      return { tone: 'primary', label: 'DUBBING', dot: true };
    case 'synthesizing':
      return { tone: 'primary', label: 'SYNTHESIZING', dot: true };
    case 'mixing':
      return { tone: 'primary', label: 'MIXING', dot: true };
    case 'analyzing':
      return { tone: 'primary', label: 'ANALYZING', dot: true };
    case 'in_progress':
      return { tone: 'primary', label: 'IN PROGRESS', dot: true };
    case 'queued':
      return { tone: 'info', label: 'QUEUED' };
    case 'queued_gpu':
      return { tone: 'info', label: 'WAIT GPU' };
    case 'queued_cpu_dsp':
      return { tone: 'info', label: 'WAIT DSP' };
    case 'queued_llm':
      return { tone: 'info', label: 'WAIT LLM' };
    case 'queued_tts':
      return { tone: 'info', label: 'WAIT TTS' };
    case 'queued_mix':
      return { tone: 'info', label: 'WAIT MIX' };
    case 'queued_publish':
      return { tone: 'info', label: 'WAIT PUB' };
    case 'held':
    case 'paused':
      return { tone: 'warning', label: 'PAUSED' };
    case 'planning':
      return { tone: 'info', label: 'PLANNING' };
    case 'pending':
      return { tone: 'info', label: 'PENDING' };
    case 'awaiting_review':
    case 'dub_review':
      return { tone: 'warning', label: 'DUB REVIEW', dot: true };
    case 'awaiting_approval':
    case 'needs_approval':
    case 'awaiting':
      return { tone: 'warning', label: 'AWAITING REVIEW', dot: true };
    case 'recheck':
    case 'needs_tts_reconciliation':
      return { tone: 'warning', label: 'RECHECK', dot: true };
    case 'failed':
      return { tone: 'danger', label: 'FAILED', dot: true };
    case 'error':
      return { tone: 'danger', label: 'ERROR', dot: true };
    case 'cancelled':
    case 'canceled':
      return { tone: 'neutral', label: 'CANCELLED' };
    case 'stopped':
      return { tone: 'neutral', label: 'STOPPED' };
    case 'no_dub':
      return { tone: 'neutral', label: 'NO DUB' };
    default:
      return { tone: 'neutral', label: fallbackLabel(status, 'UNKNOWN') };
  }
}

/** 5. Canonical media hierarchy / entity kind (`MOVIE`, `SERIES`, `SEASON`, `EPISODE`, `COLLECTION`). */
export function mediaKindBadge(kind: string | null | undefined): BadgeSpec {
  switch (norm(kind)) {
    case 'movie':
    case 'film':
      return { tone: 'primary', label: 'MOVIE' };
    case 'tv':
    case 'series':
    case 'show':
      return { tone: 'accent', label: 'SERIES' };
    case 'episode':
      return { tone: 'accent', label: 'EPISODE' };
    case 'season':
      return { tone: 'info', label: 'SEASON' };
    case 'collection':
      return { tone: 'gold', label: 'COLLECTION' };
    case 'batch':
      return { tone: 'neutral', label: 'BATCH' };
    default:
      return { tone: 'neutral', label: fallbackLabel(kind, 'MEDIA') };
  }
}

/** 6. System health, auth roles & recommendation status badges. */
export function systemStatusBadge(status: string | null | undefined): BadgeSpec {
  const key = norm(status);
  switch (key) {
    case 'live':
      return { tone: 'success', label: 'LIVE', dot: true };
    case 'online':
      return { tone: 'success', label: 'ONLINE', dot: true };
    case 'healthy':
      return { tone: 'success', label: 'HEALTHY' };
    case 'ready':
      return { tone: 'success', label: 'READY' };
    case 'connected':
      return { tone: 'success', label: 'CONNECTED' };
    case 'ok':
      return { tone: 'success', label: 'OK' };
    case 'set':
      return { tone: 'success', label: 'SET' };
    case 'reconnecting':
      return { tone: 'warning', label: 'RECONNECTING' };
    case 'degraded':
      return { tone: 'warning', label: 'DEGRADED' };
    case 'warn':
    case 'warning':
      return { tone: 'warning', label: 'WARN' };
    case 'needs_key':
      return { tone: 'warning', label: 'NEEDS KEY' };
    case 'disabled':
      return { tone: 'warning', label: 'DISABLED' };
    case 'paused':
      return { tone: 'warning', label: 'PAUSED' };
    case 'offline':
      return { tone: 'danger', label: 'OFFLINE', dot: true };
    case 'error':
      return { tone: 'danger', label: 'ERROR', dot: true };
    case 'fail':
      return { tone: 'danger', label: 'FAIL' };
    case 'fail_closed':
      return { tone: 'danger', label: 'FAIL-CLOSED' };
    case 'admin':
      return { tone: 'primary', label: 'ADMIN' };
    case 'sso':
      return { tone: 'primary', label: 'SSO' };
    case 'hybrid':
      return { tone: 'primary', label: 'HYBRID' };
    case 'viewer':
      return { tone: 'info', label: 'VIEWER' };
    case 'view_only':
      return { tone: 'info', label: 'VIEW-ONLY' };
    case 'builtin':
      return { tone: 'info', label: 'BUILTIN' };
    case 'info':
      return { tone: 'info', label: 'INFO' };
    case 'vip':
      return { tone: 'gold', label: 'VIP' };
    case 'best':
      return { tone: 'gold', label: 'BEST' };
    case 'recommended':
      return { tone: 'gold', label: 'RECOMMENDED' };
    default:
      return { tone: 'neutral', label: fallbackLabel(status, 'STATUS') };
  }
}

/** Canonical semantic tone for a media type label ("movie", "tv", ...). */
export function typeBadgeTone(type: string | null | undefined): BadgeTone {
  return mediaKindBadge(type).tone;
}

/** Legacy variant helper kept for backwards compatibility during migration. */
export function typeBadgeVariant(type: string | null | undefined): BadgeVariant {
  switch (mediaKindBadge(type).tone) {
    case 'primary':
      return 'primary';
    case 'accent':
      return norm(type) === 'episode' ? 'episode' : 'purple';
    case 'info':
      return 'info';
    case 'gold':
      return 'gold';
    default:
      return 'default';
  }
}
