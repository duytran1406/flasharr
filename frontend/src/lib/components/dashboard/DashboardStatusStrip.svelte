<script lang="ts">
  import { resolve } from '$app/paths';
  import { countUp, animateRing } from '$lib/animations';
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
      <span class="sc-accent-dot" aria-hidden="true"></span>
      <span class="sc-label">LIBRARY SUMMARY</span>
      <span class="sc-meta-tag">
        {#if libraryStats && libraryStats.total_size_on_disk > 0}
          {formatDiskSize(libraryStats.total_size_on_disk)}
        {:else if libraryStats}
          SYNCED
        {:else}
          STANDBY
        {/if}
      </span>
    </div>

    <div class="sc-banner">
      <div class="banner-dots" aria-hidden="true"></div>
      {#if libraryStats}
        <div class="library-stats-row">
          <div class="library-metrics">
            <div class="library-stat">
              <span class="stat-value" use:countUp={libraryStats.movie_count}
                >{libraryStats.movie_count}</span
              >
              <span class="stat-label">MOVIES</span>
            </div>
            <div class="stat-divider" aria-hidden="true"></div>
            <div class="library-stat">
              <span class="stat-value" use:countUp={libraryStats.series_count}
                >{libraryStats.series_count}</span
              >
              <span class="stat-label">SERIES</span>
            </div>
            <div class="stat-divider" aria-hidden="true"></div>
            <div class="library-stat">
              <span class="stat-value" use:countUp={libraryStats.episodes_with_files}
                >{libraryStats.episodes_with_files}</span
              >
              <span class="stat-label">EPISODES</span>
            </div>
          </div>

          <div class="coverage-ring" title={`Library file coverage: ${avgCoverage}%`}>
            <svg viewBox="0 0 48 48" class="ring-svg" aria-hidden="true">
              <circle cx="24" cy="24" r="20" class="ring-track" />
              <circle
                cx="24"
                cy="24"
                r="20"
                class="ring-fill"
                use:animateRing={{ progress: avgCoverage }}
              />
            </svg>
            <div class="ring-text">
              <span class="ring-value">{avgCoverage}</span>
              <span class="ring-pct">%</span>
            </div>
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
      <span class="sc-accent-dot" aria-hidden="true"></span>
      <span class="sc-label">ACCOUNT STATUS</span>
      <span
        class="sc-meta-tag"
        class:tag-ready={providerSummary.tone === 'ready'}
        class:tag-warn={providerSummary.tone === 'warn'}
      >
        {providerSummary.statusTag.toUpperCase()}
      </span>
    </div>

    <div class="sc-banner">
      <div class="banner-dots" aria-hidden="true"></div>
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
      <span class="sc-accent-dot" aria-hidden="true"></span>
      <span class="sc-label">SYSTEM HEALTH</span>
      <span
        class="sc-meta-tag"
        class:tag-ready={!doctorReport || doctorReport.overall_status === 'OK'}
        class:tag-warn={doctorReport?.overall_status === 'WARN'}
        class:tag-fail={doctorReport?.overall_status === 'FAIL'}
      >
        {doctorReport?.overall_status === 'FAIL'
          ? `${doctorReport.summary.fail} FAIL`
          : doctorReport?.overall_status === 'WARN'
            ? `${doctorReport.summary.warn} WARN`
            : 'HEALTHY'}
      </span>
    </div>

    <div class="sc-banner">
      <div class="banner-dots" aria-hidden="true"></div>
      <div class="health-strip">
        <div class="health-item" class:online={radarrConnected}>
          <div class="health-name-row">
            <span class="led-dot" aria-hidden="true"></span>
            <span class="health-service">Movies</span>
          </div>
          <span class="health-state">{radarrConnected ? 'ONLINE' : 'STANDBY'}</span>
        </div>

        <div class="health-divider" aria-hidden="true"></div>

        <div class="health-item" class:online={sonarrConnected}>
          <div class="health-name-row">
            <span class="led-dot" aria-hidden="true"></span>
            <span class="health-service">Series</span>
          </div>
          <span class="health-state">{sonarrConnected ? 'ONLINE' : 'STANDBY'}</span>
        </div>

        <div class="health-divider" aria-hidden="true"></div>

        <div
          class="health-item"
          class:online={!doctorReport || doctorReport.overall_status === 'OK'}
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
              : 'READY'}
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
    gap: 0.85rem;
    align-items: stretch;
    min-width: 0;
  }

  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    border-radius: var(--cui-radius-card, 12px);
    background: var(--cui-glass-heavy);
    border: 1px solid color-mix(in srgb, var(--card-accent, var(--cui-primary)) 32%, transparent);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
    text-decoration: none;
    color: inherit;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-base) var(--cui-ease-standard);
  }

  @media (hover: hover) {
    .status-card-v5:hover {
      transform: translateY(-2px);
      border-color: color-mix(in srgb, var(--card-accent, var(--cui-primary)) 72%, transparent);
      box-shadow:
        0 0 0 1px color-mix(in srgb, var(--card-accent, var(--cui-primary)) 28%, transparent),
        0 12px 30px color-mix(in srgb, var(--cui-surface-0) 82%, transparent),
        0 0 24px color-mix(in srgb, var(--card-accent, var(--cui-primary)) 22%, transparent);
    }
  }

  .card-library {
    --card-accent: var(--cui-score-elite);
  }
  .card-account {
    --card-accent: var(--cui-gold);
  }
  .card-account.card-warn {
    --card-accent: var(--cui-warning);
  }
  .card-account.card-idle {
    --card-accent: var(--cui-primary);
  }
  .card-system {
    --card-accent: var(--cui-secondary);
  }
  .card-system.card-warn {
    --card-accent: var(--cui-warning);
  }
  .card-system.card-fail {
    --card-accent: var(--cui-danger);
  }

  .sc-head {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.46rem 0.85rem;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-text-primary) 7%, transparent);
    background: color-mix(in srgb, var(--cui-text-primary) 2%, transparent);
  }

  .sc-accent-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--card-accent, var(--cui-primary));
    box-shadow: 0 0 8px color-mix(in srgb, var(--card-accent, var(--cui-primary)) 75%, transparent);
    flex-shrink: 0;
  }

  .sc-label {
    font-family: var(--cui-font-mono);
    font-size: 0.58rem;
    font-weight: 900;
    letter-spacing: 0.14em;
    color: var(--cui-text-secondary);
    white-space: nowrap;
  }

  .sc-meta-tag {
    margin-left: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.58rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    color: var(--card-accent, var(--cui-text-secondary));
    white-space: nowrap;
  }

  .sc-meta-tag.tag-ready {
    color: var(--cui-secondary);
  }

  .sc-meta-tag.tag-warn {
    color: var(--cui-warning);
  }

  .sc-meta-tag.tag-fail {
    color: var(--cui-danger);
  }

  .sc-banner {
    position: relative;
    z-index: 1;
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 0.6rem 0.88rem 0.65rem;
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--card-accent, var(--cui-primary)) 19%, transparent) 0%,
      color-mix(in srgb, var(--card-accent, var(--cui-primary)) 6%, transparent) 58%,
      transparent 100%
    );
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      color-mix(in srgb, var(--cui-surface-0) 36%, transparent) 1px,
      transparent 1px
    );
    background-size: 6px 6px;
    pointer-events: none;
  }

  .library-stats-row {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem;
    min-width: 0;
  }

  .library-metrics {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    min-width: 0;
  }

  .library-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .stat-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 1.24rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    line-height: 1;
  }

  .stat-label {
    font-family: var(--cui-font-mono);
    font-size: 0.5rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--cui-text-secondary);
  }

  .stat-divider {
    width: 1px;
    height: 22px;
    background: color-mix(in srgb, var(--cui-text-primary) 12%, transparent);
    flex-shrink: 0;
  }

  .coverage-ring {
    position: relative;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
  }

  .ring-svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
  }

  .ring-track {
    fill: none;
    stroke: color-mix(in srgb, var(--cui-text-primary) 9%, transparent);
    stroke-width: 3.2;
  }

  .ring-fill {
    fill: none;
    stroke: var(--card-accent, var(--cui-score-elite));
    stroke-width: 3.2;
    stroke-linecap: round;
    stroke-dasharray: 125.6;
    transition: stroke-dashoffset 0.6s cubic-bezier(0.16, 1, 0.3, 1);
    filter: drop-shadow(
      0 0 5px color-mix(in srgb, var(--card-accent, var(--cui-score-elite)) 60%, transparent)
    );
  }

  .ring-text {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .ring-value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.74rem;
    font-weight: 900;
    color: var(--cui-text-primary);
    line-height: 1;
  }

  .ring-pct {
    font-size: 0.48rem;
    font-weight: 700;
    color: var(--cui-text-secondary);
    line-height: 1;
  }

  .sc-empty-line {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .sc-empty-line strong {
    font-size: 0.78rem;
    color: var(--cui-text-primary);
  }

  .sc-empty-line span {
    font-size: 0.66rem;
    color: var(--cui-text-secondary);
  }

  .account-info-v5 {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .acc-headline {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.25;
  }

  .acc-subline {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.65rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.3;
  }

  .health-strip {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
  }

  .health-item {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .health-name-row {
    display: flex;
    align-items: center;
    gap: 0.36rem;
  }

  .led-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .health-item.online .led-dot {
    background: var(--cui-secondary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-secondary) 75%, transparent);
    animation: pulse-glow 2.2s ease-in-out infinite;
  }

  .health-item.warn .led-dot {
    background: var(--cui-warning);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-warning) 75%, transparent);
  }

  .health-item.fail .led-dot {
    background: var(--cui-danger);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-danger) 75%, transparent);
  }

  @keyframes pulse-glow {
    0%,
    100% {
      opacity: 0.78;
    }
    50% {
      opacity: 1;
    }
  }

  .health-service {
    font-size: 0.72rem;
    font-weight: 700;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .health-state {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.58rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--cui-text-tertiary);
    padding-left: 0.8rem;
    white-space: nowrap;
  }

  .health-item.online .health-state {
    color: var(--cui-secondary);
  }

  .health-item.warn .health-state {
    color: var(--cui-warning);
  }

  .health-item.fail .health-state {
    color: var(--cui-danger);
  }

  .health-divider {
    width: 1px;
    height: 24px;
    background: color-mix(in srgb, var(--cui-text-primary) 12%, transparent);
    flex-shrink: 0;
  }

  @media (max-width: 767px) {
    .status-section {
      grid-template-columns: 1fr;
    }
  }
</style>
