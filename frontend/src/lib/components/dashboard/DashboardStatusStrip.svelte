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
      <h2>Library</h2>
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
      {#if libraryStats}
        <div class="library-stats-row">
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

          <div class="library-stat" title={`Library file coverage: ${avgCoverage}%`}>
            <span class="stat-value">{avgCoverage}%</span>
            <span class="stat-label">Coverage</span>
          </div>
        </div>
      {:else}
        <div class="sc-empty-line">
          <strong>Library ready</strong>
          <span>Add movies or series to track coverage</span>
        </div>
      {/if}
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
      <h2>Account</h2>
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
            <span class="health-service">Movies</span>
          </div>
          <span class="health-state">{radarrConnected ? 'Online' : 'Standby'}</span>
        </div>

        <div class="health-item" class:online={sonarrConnected}>
          <div class="health-name-row">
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
    grid-template-columns: 1.25fr 1fr 1fr;
    background: var(--cui-surface-1);
    border-block: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .status-card-v5 {
    padding: var(--cui-space-sm);
    text-decoration: none;
    color: inherit;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .status-card-v5 + .status-card-v5 {
    border-inline-start: 1px solid var(--cui-glass-border);
  }
  .sc-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-xs);
  }
  h2 {
    margin: 0;
    color: var(--cui-text-primary);
    font: 600 var(--cui-text-base) var(--cui-font-heading);
  }
  .sc-meta-tag {
    margin-inline-start: auto;
    font-variant-numeric: tabular-nums;
  }
  .sc-head :global(svg),
  .stat-value {
    color: var(--cui-primary);
  }
  .tag-ready,
  .online .health-state {
    color: var(--cui-secondary);
  }
  .tag-warn,
  .warn .health-state {
    color: var(--cui-warning);
  }
  .tag-fail,
  .fail .health-state {
    color: var(--cui-danger);
  }
  .library-stats-row,
  .health-strip {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    justify-content: space-between;
  }
  .library-metrics {
    display: contents;
  }
  .library-stat,
  .health-item,
  .sc-empty-line,
  .account-info-v5 {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
    min-width: 0;
  }
  .stat-value {
    font: 600 var(--cui-text-sm) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  .health-service,
  .sc-empty-line strong,
  .acc-headline {
    color: var(--cui-text-primary);
    font-weight: 600;
    line-height: 1.5;
  }
  @media (hover: hover) {
    .status-card-v5:hover {
      background: var(--cui-surface-hover);
    }
    .status-card-v5:hover h2 {
      color: var(--cui-primary);
    }
  }
  @media (max-width: 800px) {
    .status-section {
      grid-template-columns: minmax(0, 1fr);
    }
    .status-card-v5 + .status-card-v5 {
      border-inline-start: none;
      border-top: 1px solid var(--cui-glass-border);
    }
  }
</style>
