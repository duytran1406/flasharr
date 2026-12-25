<!-- Lucian UX/UI Prompt #426 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#426 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Film, Server, Tv } from 'lucide-svelte';
  import { formatDiskSize, type LibraryOverview } from '$lib/stores/arr';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import { summarizeDashboardSystemHealth, type ProviderSummaryView } from './dashboardHelpers';

  interface Props {
    account: { email: string; rank?: string; expiry?: string };
    isAccountVip: boolean;
    libraryStats: LibraryOverview | null;
    avgCoverage: number;
    providerSummary: ProviderSummaryView;
    radarrConnected: boolean;
    sonarrConnected: boolean;
    doctorReport: SystemDoctorReportDto | null;
    instances?: PluginInstanceDto[];
    statuses?: Record<string, ProviderStatusDto>;
  }

  let {
    account,
    isAccountVip,
    libraryStats,
    avgCoverage,
    providerSummary,
    radarrConnected,
    sonarrConnected,
    doctorReport,
    instances = [],
    statuses = {},
  }: Props = $props();

  const DIGITS_20 = '01234567890123456789'.split('');

  const movieCount = $derived(libraryStats?.movie_count ?? 0);
  const moviesWithFiles = $derived(
    libraryStats
      ? (libraryStats.movies_with_files ??
          Math.max(0, libraryStats.movie_count - libraryStats.movies_missing))
      : 0,
  );
  const movieFillRate = $derived(
    movieCount > 0 ? Math.round((moviesWithFiles / movieCount) * 100) : 0,
  );
  const moviesCountValue = $derived(libraryStats ? movieCount.toLocaleString() : '0');
  const moviesSecondary = $derived(
    libraryStats ? `${movieFillRate}% | ${moviesWithFiles}/${movieCount}` : 'Not connected',
  );

  const seriesCount = $derived(libraryStats?.series_count ?? 0);
  const episodesWithFiles = $derived(libraryStats?.episodes_with_files ?? 0);
  const totalTrackedEpisodes = $derived(
    libraryStats ? libraryStats.episodes_with_files + libraryStats.episodes_missing : 0,
  );
  const episodeFillRate = $derived(
    totalTrackedEpisodes > 0 ? Math.round((episodesWithFiles / totalTrackedEpisodes) * 100) : 0,
  );
  const seriesCountValue = $derived(libraryStats ? seriesCount.toLocaleString() : '0');
  const seriesSecondary = $derived(
    libraryStats
      ? `${episodeFillRate}% | ${episodesWithFiles.toLocaleString()} episodes - ${seriesCount} Series`
      : 'Not connected',
  );

  const systemHealth = $derived(
    summarizeDashboardSystemHealth(
      {
        email: account.email,
        rank: account.rank ?? providerSummary.statusTag,
        expiry: account.expiry ?? 'N/A',
      },
      isAccountVip,
      instances,
      statuses,
      doctorReport,
    ),
  );

  function parseParts(value: string): Array<{ isDigit: boolean; ch: string; k: number }> {
    let k = 0;
    return value.split('').map((ch) => {
      if (/\d/.test(ch)) {
        const part = { isDigit: true, ch, k };
        k += 1;
        return part;
      }
      return { isDigit: false, ch, k: 0 };
    });
  }

  let root = $state<HTMLElement | null>(null);
  let shown = $state(false);
  let cellEls = $state<Array<HTMLAnchorElement | null>>([null, null, null]);
  const lastRoll = [0, 0, 0];

  function isReducedMotion(): boolean {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
    return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function rollCell(idx: number) {
    if (!shown || isReducedMotion()) return;
    const now = Date.now();
    if (now - lastRoll[idx] < 900) return;
    lastRoll[idx] = now;
    const cell = cellEls[idx];
    if (!cell) return;
    const tracks = cell.querySelectorAll<HTMLElement>('.u426-col > span');
    tracks.forEach((track) => {
      const target = Number(track.dataset.d ?? 0);
      track.style.transition = 'none';
      track.style.setProperty('--d', String(target));
    });
    void cell.offsetWidth;
    tracks.forEach((track) => {
      const target = Number(track.dataset.d ?? 0);
      track.style.transition = '';
      track.style.setProperty('--d', String(target + 10));
    });
  }

  onMount(() => {
    if (!root) return;
    if (isReducedMotion() || typeof IntersectionObserver === 'undefined') {
      shown = true;
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          shown = true;
          io.disconnect();
        }
      },
      { threshold: 0.2 },
    );
    io.observe(root);
    return () => io.disconnect();
  });
</script>

<section
  class="ux u426 status-strip"
  aria-label="Movies library, TV series library and system status"
  bind:this={root}
>
  <ul class="u426-cd bento-card">
    <li>
      <a
        bind:this={cellEls[0]}
        href={resolve('/library')}
        class="u426-c status-item"
        aria-label={`Movies Library: ${moviesCountValue} movies, ${moviesSecondary}`}
        title={libraryStats
          ? `Movies Library · ${moviesWithFiles}/${movieCount} on disk (${movieFillRate}%) · ${formatDiskSize(libraryStats.movies_size_on_disk)} · avg coverage ${avgCoverage}%`
          : 'Movies library not connected'}
        onpointerenter={() => rollCell(0)}
      >
        <div class="u426-eyebrow">
          <Film size={12} aria-hidden="true" />
          <span>Movies Library</span>
        </div>
        <div class="u426-primary-row">
          <span class="u426-n" aria-hidden="true">
            {#each parseParts(moviesCountValue) as part, idx (idx)}
              {#if part.isDigit}
                {@const d = Number(part.ch)}
                <span class="u426-col">
                  <span data-d={d} style:--k={part.k} style:--d={shown ? d + 10 : 0}>
                    {#each DIGITS_20 as digit, di (di)}<b>{digit}</b>{/each}
                  </span>
                </span>
              {:else}
                <i>{part.ch}</i>
              {/if}
            {/each}
          </span>
          <span class="u426-unit">movies</span>
        </div>
        <small class="u426-sec">{moviesSecondary}</small>
        <span class="u426-track" aria-hidden="true">
          <span class="u426-fill" style:width={`${libraryStats ? movieFillRate : 0}%`}></span>
        </span>
      </a>
    </li>

    <li>
      <a
        bind:this={cellEls[1]}
        href={resolve('/library')}
        class="u426-c status-item"
        aria-label={`TV Series Library: ${seriesCountValue} series, ${seriesSecondary}`}
        title={libraryStats
          ? `TV Series Library · ${episodesWithFiles.toLocaleString()}/${totalTrackedEpisodes.toLocaleString()} episodes (${episodeFillRate}%) across ${seriesCount} series · ${formatDiskSize(libraryStats.series_size_on_disk)}`
          : 'TV series library not connected'}
        onpointerenter={() => rollCell(1)}
      >
        <div class="u426-eyebrow">
          <Tv size={12} aria-hidden="true" />
          <span>TV Series Library</span>
        </div>
        <div class="u426-primary-row">
          <span class="u426-n" aria-hidden="true">
            {#each parseParts(seriesCountValue) as part, idx (idx)}
              {#if part.isDigit}
                {@const d = Number(part.ch)}
                <span class="u426-col">
                  <span data-d={d} style:--k={part.k} style:--d={shown ? d + 10 : 0}>
                    {#each DIGITS_20 as digit, di (di)}<b>{digit}</b>{/each}
                  </span>
                </span>
              {:else}
                <i>{part.ch}</i>
              {/if}
            {/each}
          </span>
          <span class="u426-unit">series</span>
        </div>
        <small class="u426-sec">{seriesSecondary}</small>
        <span class="u426-track" aria-hidden="true">
          <span class="u426-fill" style:width={`${libraryStats ? episodeFillRate : 0}%`}></span>
        </span>
      </a>
    </li>

    <li>
      <a
        bind:this={cellEls[2]}
        href={resolve('/settings')}
        class="u426-c status-item system"
        data-tone={systemHealth.tone}
        aria-label={`System Status: ${systemHealth.label}. ${systemHealth.items.map((item) => `${item.label}: ${item.value}`).join(', ')}`}
        title={`System Status: ${systemHealth.label} · Movies ${radarrConnected ? 'online' : 'offline'} · Series ${sonarrConnected ? 'online' : 'offline'}${systemHealth.totalChecks > 0 ? ` · Doctor ${systemHealth.okChecks}/${systemHealth.totalChecks}` : ''}`}
      >
        <div class="u426-eyebrow eyebrow-split">
          <span class="eyebrow-left">
            <Server size={12} aria-hidden="true" />
            <span>System Status</span>
          </span>
          {#if systemHealth.totalChecks > 0}
            <span class="doctor-count">{systemHealth.okChecks}/{systemHealth.totalChecks}</span>
          {/if}
        </div>
        <div class="sys-primary" data-tone={systemHealth.tone}>
          <span class="sys-dot" aria-hidden="true"></span>
          <span>{systemHealth.label}</span>
        </div>
        <div class="sys-subgrid">
          {#each systemHealth.items as item (item.key)}
            <div class="sys-subitem" data-tone={item.tone}>
              <span class="sys-subdot" aria-hidden="true"></span>
              <span class="sys-sublabel">{item.label}</span>
              <span class="sys-subval">{item.value}</span>
            </div>
          {/each}
        </div>
      </a>
    </li>
  </ul>
</section>

<style>
  .u426 {
    position: relative;
    flex: none;
    width: 100%;
    min-width: 0;
  }

  .u426-cd {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.35fr);
    width: 100%;
    margin: 0;
    padding: 0;
    list-style: none;
    border-radius: var(--cui-radius-card);
  }

  .u426-cd > li {
    position: relative;
    min-width: 0;
    display: flex;
  }

  .u426-cd > li + li::before {
    content: '';
    position: absolute;
    left: 0;
    top: 14px;
    bottom: 14px;
    width: 1px;
    background: var(--cui-glass-border);
    pointer-events: none;
  }

  .u426-c {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 4px;
    width: 100%;
    min-width: 0;
    min-height: 92px;
    padding: 11px 16px;
    color: var(--cui-text-primary);
    text-decoration: none;
    cursor: pointer;
    transition: background-color 0.2s var(--cui-ease-out);
  }

  .u426-c:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -3px;
  }

  @media (hover: hover) and (pointer: fine) {
    .u426-c:hover {
      background: var(--cui-surface-hover);
    }
  }

  .u426-eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    font-size: 0.6875rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    white-space: nowrap;
  }

  .u426-eyebrow :global(svg) {
    color: var(--cui-primary);
    opacity: 0.9;
  }

  .eyebrow-split {
    justify-content: space-between;
  }

  .eyebrow-left {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .doctor-count {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .u426-primary-row {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .u426-n {
    display: flex;
    align-items: center;
    height: 30px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-2xl);
    line-height: 30px;
    font-weight: 800;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
  }

  .u426-unit {
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-tertiary);
  }

  .u426-n i {
    font-style: normal;
    opacity: 0.72;
  }

  .u426-col {
    display: block;
    height: 30px;
    overflow: hidden;
  }

  .u426-col > span {
    display: flex;
    flex-direction: column;
    transform: translateY(calc(var(--d, 0) * -30px));
    transition: transform 1.3s cubic-bezier(0.25, 1.12, 0.4, 1);
    transition-delay: calc(var(--k, 0) * 70ms);
  }

  .u426-col > span b {
    display: block;
    height: 30px;
    padding: 0 0.5px;
    font-weight: inherit;
    text-align: center;
  }

  .u426-sec {
    max-width: 100%;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 500;
    color: var(--cui-text-secondary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .u426-track {
    width: 100%;
    height: 2px;
    margin-top: 2px;
    background: var(--cui-line);
    border-radius: 999px;
    overflow: hidden;
  }

  .u426-fill {
    display: block;
    height: 100%;
    background: var(--cui-primary);
    border-radius: 999px;
    transition: width 0.5s var(--cui-ease-out);
  }

  .sys-primary {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    font-family: var(--cui-font-heading);
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--cui-text-primary);
  }

  .sys-dot,
  .sys-subdot {
    border-radius: 50%;
    flex: none;
    background: var(--cui-text-tertiary);
  }

  .sys-dot {
    width: 8px;
    height: 8px;
  }

  .sys-subdot {
    width: 6px;
    height: 6px;
  }

  [data-tone='success'] .sys-dot,
  .sys-subitem[data-tone='success'] .sys-subdot {
    background: var(--cui-success);
  }

  [data-tone='warning'] .sys-dot,
  .sys-subitem[data-tone='warning'] .sys-subdot {
    background: var(--cui-warning);
  }

  [data-tone='danger'] .sys-dot,
  .sys-subitem[data-tone='danger'] .sys-subdot {
    background: var(--cui-danger);
  }

  .sys-primary[data-tone='success'] {
    color: var(--cui-success);
  }

  .sys-primary[data-tone='warning'] {
    color: var(--cui-warning);
  }

  .sys-primary[data-tone='danger'] {
    color: var(--cui-danger);
  }

  .sys-subgrid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 3px 10px;
    width: 100%;
    margin-top: 2px;
  }

  .sys-subitem {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-size: 11px;
    line-height: 1.3;
    white-space: nowrap;
  }

  .sys-sublabel {
    color: var(--cui-text-tertiary);
    flex: none;
  }

  .sys-subval {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sys-subitem[data-tone='muted'] .sys-subval {
    color: var(--cui-text-tertiary);
    font-weight: 500;
  }

  .sys-subitem[data-tone='warning'] .sys-subval {
    color: var(--cui-warning);
  }

  .sys-subitem[data-tone='danger'] .sys-subval {
    color: var(--cui-danger);
  }

  @container stage (width < 520px) {
    .u426-cd {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .u426-cd > li:nth-child(3) {
      grid-column: 1 / -1;
    }

    .u426-cd > li:nth-child(3)::before {
      left: 14px;
      right: 14px;
      top: 0;
      bottom: auto;
      width: auto;
      height: 1px;
    }
  }

  @media (max-width: 720px) {
    .u426-cd {
      grid-template-columns: 1fr;
    }

    .u426-cd > li:nth-child(3) {
      grid-column: auto;
    }

    .u426-cd > li + li::before {
      left: 14px;
      right: 14px;
      top: 0;
      bottom: auto;
      width: auto;
      height: 1px;
    }

    .u426-c {
      min-height: 0;
      padding: var(--cui-space-sm) var(--cui-space-md);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u426-col > span,
    .u426-fill {
      transition: none !important;
    }
  }
</style>
