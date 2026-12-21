<script lang="ts">
  import { resolve } from '$app/paths';
  import { Activity, Library, UserRound } from 'lucide-svelte';
  import { formatDiskSize, type LibraryOverview } from '$lib/stores/arr';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import type { ProviderSummaryView } from './dashboardHelpers';

  interface Props {
    libraryStats: LibraryOverview | null;
    avgCoverage: number;
    providerSummary: ProviderSummaryView;
    radarrConnected: boolean;
    sonarrConnected: boolean;
    doctorReport: SystemDoctorReportDto | null;
  }

  let {
    libraryStats,
    avgCoverage,
    providerSummary,
    radarrConnected,
    sonarrConnected,
    doctorReport,
  }: Props = $props();
</script>

<section class="status-section" aria-label="Library, account, and system status">
  <!-- Card 1: Library Summary -->
  <a href={resolve('/library')} class="status-card-v5 card-library">
    <div class="sc-head">
      <Library size={16} aria-hidden="true" />
      <h2>Library summary</h2>
      <span class="sc-meta-tag">
        {#if libraryStats && libraryStats.total_size_on_disk > 0}
          {formatDiskSize(libraryStats.total_size_on_disk)}
        {:else if libraryStats}
          Synced
        {:else}
          Standby
        {/if}
      </span>
    </div>

    <div class="sc-banner">
      <div class="library-stats-row">
        {#if libraryStats}
          <div class="library-metrics">
            <div class="library-stat">
              <span class="stat-value">{libraryStats.movie_count}</span>
              <span class="stat-label">Movies</span>
            </div>
            <div class="library-stat">
              <span class="stat-value">{libraryStats.series_count}</span>
              <span class="stat-label">Series</span>
            </div>
            <div class="library-stat">
              <span class="stat-value">{libraryStats.episodes_with_files}</span>
              <span class="stat-label">Episodes</span>
            </div>
          </div>
        {:else}
          <div class="sc-empty-line">
            <strong>Library ready</strong>
            <span>Add movies or series to track coverage</span>
          </div>
        {/if}
        <div
          class="coverage-ring"
          role="img"
          aria-label={libraryStats
            ? `Library file coverage: ${avgCoverage}%`
            : 'Coverage unavailable'}
        >
          <svg viewBox="0 0 48 48" class="ring-svg" aria-hidden="true">
            <circle cx="24" cy="24" r="20" class="ring-track" />
            <circle
              cx="24"
              cy="24"
              r="20"
              class="ring-fill"
              pathLength="100"
              stroke-dashoffset={100 - avgCoverage}
            />
          </svg>
          <span class="ring-text">{libraryStats ? `${avgCoverage}%` : '—'}</span>
        </div>
      </div>
    </div>
  </a>

  <!-- Card 2: Account & Providers -->
  <a
    href={resolve('/settings')}
    class="status-card-v5 card-account"
    class:card-warn={providerSummary.tone === 'warn'}
    class:card-idle={providerSummary.tone === 'idle'}
  >
    <div class="sc-head">
      <UserRound size={16} aria-hidden="true" />
      <h2>Account status</h2>
      <span
        class="sc-meta-tag"
        class:tag-ready={providerSummary.tone === 'ready'}
        class:tag-warn={providerSummary.tone === 'warn'}
      >
        {providerSummary.statusTag}
      </span>
    </div>

    <div class="sc-banner">
      <div class="account-info-v5">
        <div class="acc-headline" title={providerSummary.headline}>
          {providerSummary.headline}
        </div>
        <div class="acc-subline" title={providerSummary.subline}>
          {providerSummary.subline}
        </div>
      </div>
    </div>
  </a>

  <!-- Card 3: System Health -->
  <a
    href={resolve('/settings')}
    class="status-card-v5 card-system"
    class:card-warn={doctorReport?.overall_status === 'WARN'}
    class:card-fail={doctorReport?.overall_status === 'FAIL'}
  >
    <div class="sc-head">
      <Activity size={16} aria-hidden="true" />
      <h2>System health</h2>
      <span
        class="sc-meta-tag"
        class:tag-ready={doctorReport?.overall_status === 'OK'}
        class:tag-warn={doctorReport?.overall_status === 'WARN'}
        class:tag-fail={doctorReport?.overall_status === 'FAIL'}
      >
        {doctorReport?.overall_status === 'FAIL'
          ? `${doctorReport.summary.fail} FAIL`
          : doctorReport?.overall_status === 'WARN'
            ? `${doctorReport.summary.warn} WARN`
            : doctorReport
              ? 'Healthy'
              : 'No report'}
      </span>
    </div>

    <div class="sc-banner">
      <div class="health-strip">
        <div class="health-item" class:online={radarrConnected}>
          <div class="health-name-row">
            <span class="led-dot" aria-hidden="true"></span>
            <span class="health-service">Movies</span>
          </div>
          <span class="health-state">{radarrConnected ? 'Online' : 'Standby'}</span>
        </div>

        <div class="health-item" class:online={sonarrConnected}>
          <div class="health-name-row">
            <span class="led-dot" aria-hidden="true"></span>
            <span class="health-service">Series</span>
          </div>
          <span class="health-state">{sonarrConnected ? 'Online' : 'Standby'}</span>
        </div>

        <div
          class="health-item"
          class:online={doctorReport?.overall_status === 'OK'}
          class:warn={doctorReport?.overall_status === 'WARN'}
          class:fail={doctorReport?.overall_status === 'FAIL'}
        >
          <div class="health-name-row">
            <span class="led-dot" aria-hidden="true"></span>
            <span class="health-service">Doctor</span>
          </div>
          <span class="health-state">
            {doctorReport
              ? doctorReport.overall_status === 'OK'
                ? `${doctorReport.summary.ok}/${doctorReport.summary.ok} OK`
                : doctorReport.overall_status === 'WARN'
                  ? `${doctorReport.summary.warn} WARN`
                  : `${doctorReport.summary.fail} FAIL`
              : 'Unknown'}
          </span>
        </div>
      </div>
    </div>
  </a>
</section>

<style>
  .status-section {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--cui-space-sm);
    min-width: 0;
  }
  .status-card-v5 {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    min-width: 0;
    text-decoration: none;
    color: var(--cui-text-primary);
    background: var(--cui-glass-heavy);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-xl);
    box-shadow: var(--cui-shadow-glass);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .card-library {
    --card-accent: var(--cui-score-elite);
  }
  .card-account {
    --card-accent: var(--cui-gold);
  }
  .card-account.card-idle {
    --card-accent: var(--cui-primary);
  }
  .card-system {
    --card-accent: var(--cui-secondary);
  }
  .card-warn {
    --card-accent: var(--cui-warning);
  }
  .card-fail {
    --card-accent: var(--cui-danger);
  }
  @media (hover: hover) {
    .status-card-v5:hover {
      border-color: var(--card-accent);
    }
  }
  .sc-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xxs) 6px;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-bottom: 1px solid var(--cui-glass-border);
    font: 700 0.64rem/1.3 var(--cui-font-mono);
    text-transform: uppercase;
    color: color-mix(in srgb, var(--card-accent) 76%, var(--cui-text-primary));
  }
  h2 {
    margin: 0;
    color: var(--cui-text-secondary);
    font: inherit;
    letter-spacing: 0.09em;
  }
  .sc-meta-tag {
    margin-inline-start: auto;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .sc-banner {
    display: flex;
    flex-direction: column;
    justify-content: center;
    flex: 1;
    padding: 0.6rem var(--cui-space-sm);
    background:
      radial-gradient(
          color-mix(in srgb, var(--cui-surface-0) 36%, transparent) 1px,
          transparent 1px
        )
        0 0 / 6px 6px,
      linear-gradient(
        160deg,
        color-mix(in srgb, var(--card-accent) 21%, transparent),
        color-mix(in srgb, var(--card-accent) 5%, transparent) 65%,
        transparent
      );
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .library-stats-row,
  .library-metrics,
  .health-strip,
  .health-name-row {
    display: flex;
    align-items: center;
    gap: 0.35rem;
  }
  .library-stats-row,
  .library-metrics,
  .health-strip {
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .library-metrics {
    flex: 1;
  }
  .library-stat,
  .health-item,
  .sc-empty-line,
  .account-info-v5 {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .sc-empty-line {
    flex: 1;
  }
  .stat-value {
    font: 800 clamp(0.9rem, 7cqi, 1.24rem)/1.1 var(--cui-font-mono);
    color: var(--cui-text-primary);
  }
  .stat-label,
  .health-state {
    font: 700 0.6rem/1.3 var(--cui-font-mono);
    text-transform: uppercase;
  }
  .coverage-ring {
    position: relative;
    flex: none;
    width: 44px;
    height: 44px;
  }
  .ring-svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
    fill: none;
    stroke-width: 3.2;
    stroke: color-mix(in srgb, var(--cui-text-primary) 12%, transparent);
  }
  .ring-fill {
    stroke: var(--card-accent);
    stroke-dasharray: 100;
    stroke-linecap: round;
  }
  @media (prefers-reduced-motion: no-preference) {
    .ring-fill {
      transition: stroke-dashoffset 0.8s var(--cui-ease-out);
    }
    @starting-style {
      .ring-fill {
        stroke-dashoffset: 100;
      }
    }
  }
  .ring-text {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font: 800 0.7rem var(--cui-font-mono);
    color: var(--cui-text-primary);
  }
  .health-service,
  .sc-empty-line strong,
  .acc-headline {
    color: var(--cui-text-primary);
    font-weight: 700;
  }
  .acc-headline {
    font-size: var(--cui-text-sm);
  }
  .acc-subline {
    font: 500 0.69rem/1.4 var(--cui-font-mono);
  }
  .tag-ready,
  .online {
    color: var(--cui-secondary);
  }
  .tag-warn,
  .warn {
    color: var(--cui-warning);
  }
  .tag-fail,
  .fail {
    color: var(--cui-danger);
  }
  .led-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .online .led-dot,
  .warn .led-dot,
  .fail .led-dot {
    box-shadow: 0 0 8px currentColor;
  }
  .health-state {
    padding-inline-start: 0.8rem;
  }
  @container (max-width: 240px) {
    .sc-head,
    .sc-banner {
      padding-inline: var(--cui-space-xs);
    }
    .sc-head {
      font-size: 0.59rem;
    }
    .stat-label {
      font-size: 0.55rem;
    }
    .health-state {
      padding-inline-start: 0;
    }
  }
  @media (max-width: 767px) {
    .status-section {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
