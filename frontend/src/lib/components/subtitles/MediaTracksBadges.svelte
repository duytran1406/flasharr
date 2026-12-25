<script lang="ts">
  import { Captions } from 'lucide-svelte';
  import { untrack } from 'svelte';
  import DubbingStatusBadge from '$lib/components/dubbing/DubbingStatusBadge.svelte';
  import {
    formatProviderName,
    subtitlesStore,
    summarizeMediaTracks,
    type LanguageSubtitleSummary,
  } from '$lib/stores/subtitles.svelte';

  interface Props {
    fileId?: number | null;
    fallbackQuality?: string | null;
    hasFile?: boolean;
    compact?: boolean;
    buttonLabel?: string;
    dubbingPath?: string | null;
    onOpenModal?: () => void;
  }

  let {
    fileId = null,
    fallbackQuality = null,
    hasFile = false,
    compact = false,
    buttonLabel = 'Subtitles (VI/EN)',
    dubbingPath = null,
    onOpenModal,
  }: Props = $props();

  $effect(() => {
    const id = fileId;
    if (id != null && id > 0) {
      untrack(() => {
        void subtitlesStore.loadFileTracks(id);
      });
    }
  });

  const tracks = $derived(subtitlesStore.getFileTracks(fileId));
  const loading = $derived(subtitlesStore.isFileLoading(fileId));
  const fileError = $derived(subtitlesStore.getFileError(fileId));
  const summary = $derived(summarizeMediaTracks(tracks, fallbackQuality));

  const visibleAudioBadges = $derived(
    compact ? summary.audioBadges.slice(0, 2) : summary.audioBadges.slice(0, 4),
  );
  const hiddenAudioCount = $derived(
    Math.max(0, summary.audioBadges.length - visibleAudioBadges.length),
  );

  function subtitleTooltip(sub: LanguageSubtitleSummary): string {
    const label = sub.language === 'vi' ? 'Vietnamese (VI)' : 'English (EN)';
    if (sub.kind === 'both') {
      const provider = sub.sidecarProvider ? ` via ${formatProviderName(sub.sidecarProvider)}` : '';
      return `${label}: Embedded (${sub.embeddedCodec ?? 'stream'}) + Sidecar (${sub.sidecarFormat}${provider})`;
    }
    if (sub.kind === 'sidecar') {
      const provider = sub.sidecarProvider ? ` (${formatProviderName(sub.sidecarProvider)})` : '';
      const pathHint = sub.sidecarPath ? ` · ${sub.sidecarPath}` : '';
      return `${label}: Sidecar ${sub.sidecarFormat}${provider}${pathHint}`;
    }
    if (sub.kind === 'embedded') {
      return `${label}: Embedded container stream${sub.embeddedCodec ? ` (${sub.embeddedCodec})` : ''}`;
    }
    return `${label}: Missing - open Subtitles (VI/EN) to auto-fetch or search`;
  }

  function handleTriggerClick(event: MouseEvent) {
    event.stopPropagation();
    onOpenModal?.();
  }
</script>

<div class="tracks-strip" class:compact data-testid="media-tracks-badges">
  {#if loading && !tracks}
    <div class="skeleton-group" aria-label="Probing media streams">
      <span class="pill pill-skeleton w-res"></span>
      <span class="pill pill-skeleton w-codec"></span>
      <span class="pill pill-skeleton w-sub"></span>
      <span class="pill pill-skeleton w-sub"></span>
    </div>
  {:else if tracks}
    <div class="stream-pills">
      {#if !compact && summary.containerLabel}
        <span class="pill pill-neutral" title="Container format">
          {summary.containerLabel}
        </span>
      {/if}

      {#if summary.resolution}
        <span
          class="pill"
          class:pill-uhd={summary.resolution === '2160p'}
          class:pill-video={summary.resolution !== '2160p'}
          title="Video resolution"
        >
          {summary.resolution}
        </span>
      {/if}

      {#if summary.videoCodec}
        <span class="pill pill-video" title="Probed video codec">
          {summary.videoCodec}
        </span>
      {/if}

      {#if summary.hdrBadge}
        <span
          class="pill"
          class:pill-dv={summary.hdrBadge === 'DV'}
          class:pill-hdr={summary.hdrBadge !== 'DV'}
          title="Dynamic range metadata"
        >
          {summary.hdrBadge}
        </span>
      {/if}

      {#each visibleAudioBadges as audio (audio.label)}
        <span class="pill pill-audio" title={`Audio stream: ${audio.label}`}>
          {audio.label}
        </span>
      {/each}

      {#if hiddenAudioCount > 0}
        <span
          class="pill pill-neutral"
          title={summary.audioBadges
            .slice(visibleAudioBadges.length)
            .map((a) => a.label)
            .join(', ')}
        >
          +{hiddenAudioCount} AUD
        </span>
      {/if}

      {#each [summary.vi, summary.en] as sub (sub.language)}
        <span
          class="pill pill-sub"
          class:is-sidecar={sub.kind === 'sidecar' || sub.kind === 'both'}
          class:is-embedded={sub.kind === 'embedded'}
          class:is-missing={sub.kind === 'missing'}
          title={subtitleTooltip(sub)}
        >
          <span class="sub-dot" aria-hidden="true"></span>
          {sub.badgeText}
          {#if sub.hearingImpaired}
            <span class="sub-flag">HI</span>
          {/if}
        </span>
      {/each}

      {#if !compact && summary.extraSubtitleLangs.length > 0}
        <span
          class="pill pill-neutral"
          title={`Additional subtitle tracks: ${summary.extraSubtitleLangs.join(', ')}`}
        >
          +{summary.extraSubtitleLangs.length} SUB
        </span>
      {/if}
    </div>
  {:else if fileError}
    <span class="pill pill-error" title={fileError}>PROBE UNAVAILABLE</span>
  {:else if summary.resolution}
    <div class="stream-pills">
      <span class="pill pill-video">{summary.resolution}</span>
    </div>
  {:else if hasFile && !compact}
    <div class="stream-pills">
      <span class="pill pill-embedded-hint">FILE ACQUIRED</span>
    </div>
  {/if}

  {#if dubbingPath}
    <DubbingStatusBadge path={dubbingPath} {compact} />
  {/if}

  {#if onOpenModal}
    <button
      type="button"
      class="subtitles-trigger"
      class:compact
      onclick={handleTriggerClick}
      title="Inspect streams, auto-fetch VI/EN sidecars, or interactively search subtitles"
    >
      <Captions size={16} aria-hidden="true" />
      <span class="trigger-text">{buttonLabel}</span>
    </button>
  {/if}
</div>

<style>
  .tracks-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .tracks-strip.compact {
    gap: 6px;
  }

  .stream-pills,
  .skeleton-group {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.06em;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    clip-path: polygon(3px 0, 100% 0, 100% calc(100% - 3px), calc(100% - 3px) 100%, 0 100%, 0 3px);
  }

  .tracks-strip.compact .pill {
    padding: 2px 6px;
    font-size: 9.5px;
  }

  .pill-neutral {
    color: var(--cui-text-tertiary);
    background: var(--cui-surface-hover);
  }

  .pill-uhd {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .pill-video {
    color: var(--cui-text-primary);
    border-color: color-mix(in srgb, var(--cui-text-secondary) 28%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-surface-3) 82%, transparent);
  }

  .pill-dv {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 13%, transparent);
  }

  .pill-hdr {
    color: var(--cui-score-elite);
    border-color: color-mix(in srgb, var(--cui-score-elite) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-score-elite) 14%, transparent);
  }

  .pill-audio {
    color: var(--cui-text-secondary);
    border-color: color-mix(in srgb, var(--cui-info) 26%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-info) 9%, transparent);
  }

  .pill-embedded-hint {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
  }

  .pill-sub {
    text-transform: none;
  }

  .sub-dot {
    width: 5px;
    height: 5px;
    border-radius: var(--cui-radius-full);
    background: currentColor;
    flex-shrink: 0;
  }

  .pill-sub.is-sidecar {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
  }

  .pill-sub.is-embedded {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 11%, transparent);
  }

  .pill-sub.is-missing {
    color: var(--cui-text-tertiary);
    border-style: dashed;
    border-color: var(--cui-glass-border);
    background: transparent;
  }

  .pill-sub.is-missing .sub-dot {
    opacity: 0.4;
  }

  .sub-flag {
    padding: 1px 4px;
    background: color-mix(in srgb, currentColor 16%, transparent);
    font-size: 9px;
    opacity: 0.92;
  }

  .pill-error {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, transparent);
  }

  .pill-skeleton {
    height: 20px;
    border-color: var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      var(--cui-surface-2) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-2) 100%
    );
    background-size: 200% 100%;
    animation: tracks-shimmer 1.4s var(--cui-ease-standard) infinite;
  }

  .w-res {
    width: 44px;
  }
  .w-codec {
    width: 48px;
  }
  .w-sub {
    width: 52px;
  }

  @keyframes tracks-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }

  .subtitles-trigger {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding: 5px 11px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    white-space: normal;
    cursor: pointer;
    clip-path: polygon(5px 0, 100% 0, 100% calc(100% - 5px), calc(100% - 5px) 100%, 0 100%, 0 5px);
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      box-shadow var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .subtitles-trigger.compact {
    min-height: 30px;
    padding: 4px 9px;
    font-size: 10px;
  }

  .subtitles-trigger:hover {
    background: color-mix(in srgb, var(--cui-primary) 18%, var(--cui-surface-3));
    border-color: var(--cui-primary);
    color: var(--cui-text-primary);
    box-shadow: var(--cui-glow-primary);
    transform: translateY(-1px);
  }

  .subtitles-trigger:active {
    transform: translateY(0) scale(0.98);
  }

  .subtitles-trigger:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -3px;
  }
  @media (pointer: coarse), (max-width: 768px) {
    .subtitles-trigger,
    .subtitles-trigger.compact {
      min-height: var(--cui-touch-min);
    }
  }
</style>
