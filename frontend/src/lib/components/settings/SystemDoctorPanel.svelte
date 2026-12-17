<!-- Lucian UX/UI Prompt #238 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#238 -->
<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import { fetchSystemDoctor } from '$lib/api/p0';
  import type { DoctorCheckDto } from '$lib/api/generated/DoctorCheckDto';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import { formatDiskSize } from '$lib/stores/arr';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  let report = $state<SystemDoctorReportDto | null>(null);
  let loading = $state(true);
  let error = $state('');
  let expandedIds = $state<Record<string, boolean>>({});

  async function runChecks() {
    loading = true;
    error = '';
    try {
      const next = await fetchSystemDoctor();
      report = next;
      const autoExpand: Record<string, boolean> = {};
      for (const item of next.checks) {
        if (item.status !== 'OK') autoExpand[item.id] = true;
      }
      expandedIds = { ...autoExpand, ...expandedIds };
    } catch (err) {
      error = err instanceof Error ? err.message : 'Could not run System Doctor probes.';
    } finally {
      loading = false;
    }
  }

  function toggleRow(id: string) {
    expandedIds = { ...expandedIds, [id]: !expandedIds[id] };
  }

  async function copyFix(text: string) {
    await copyToClipboard(text);
    toasts.success('Remediation guidance copied to clipboard.');
  }

  function statusHeadline(rep: SystemDoctorReportDto): string {
    if (rep.overall_status === 'FAIL') return 'Action required on host configuration';
    if (rep.overall_status === 'WARN') return 'Operational with configuration advisories';
    return 'All systems operational';
  }

  function statusColorVar(st: DoctorCheckDto['status']): string {
    if (st === 'FAIL') return 'var(--cui-danger)';
    if (st === 'WARN') return 'var(--cui-warning)';
    return 'var(--cui-secondary)';
  }

  onMount(() => {
    void runChecks();
  });
</script>

<section class="bento-card doctor-panel ux" aria-labelledby="system-doctor-heading">
  <div class="bento-head cyan-accent doctor-head">
    <div class="head-left">
      <span class="material-icons" aria-hidden="true">health_and_safety</span>
      <h2 id="system-doctor-heading">ACTIONABLE SYSTEM DOCTOR</h2>
    </div>
    <div class="head-right">
      {#if report}
        <Badge variant="success" size="xs">{report.summary.ok} OK</Badge>
        {#if report.summary.warn > 0}
          <Badge variant="warning" size="xs">{report.summary.warn} WARN</Badge>
        {/if}
        {#if report.summary.fail > 0}
          <Badge variant="danger" size="xs">{report.summary.fail} FAIL</Badge>
        {/if}
      {/if}
      <Button
        variant="ghost"
        size="sm"
        icon="refresh"
        {loading}
        disabled={loading}
        onclick={() => void runChecks()}
      >
        Run Probes
      </Button>
    </div>
  </div>

  <div class="doctor-body">
    {#if error}
      <div class="doctor-error" role="alert">
        <span class="material-icons" aria-hidden="true">error_outline</span>
        <span>{error}</span>
      </div>
    {:else if report}
      <div
        class="u238-banner"
        class:is-warn={report.overall_status === 'WARN'}
        class:is-fail={report.overall_status === 'FAIL'}
      >
        <span class="u238-pulse" aria-hidden="true"></span>
        <div class="u238-copy">
          <b>{statusHeadline(report)}</b>
          <small>
            Inspected SQLite WAL mount, permissions, disk headroom, hardlink device topology,
            provider health, and BitTorrent staging.
          </small>
        </div>
      </div>

      <ul class="u072-list">
        {#each report.checks as check (check.id)}
          {@const open = Boolean(expandedIds[check.id])}
          {@const hasDrawer = Boolean(check.fix || check.detail)}
          <li class="u072-row" style={`--c:${statusColorVar(check.status)}`}>
            <div class="row-top">
              <span class="row-led" aria-hidden="true"></span>
              <span class="row-sec">{check.section}</span>
              <strong class="row-title">{check.title}</strong>
              <span class="row-msg">{check.message}</span>
              {#if hasDrawer}
                <button
                  type="button"
                  class="row-toggle"
                  aria-expanded={open}
                  onclick={() => toggleRow(check.id)}
                >
                  {open ? 'Hide' : 'Details'}
                </button>
              {/if}
            </div>

            {#if hasDrawer}
              <div class="u072-drawer" class:is-open={open}>
                <div>
                  <div class="drawer-inner">
                    {#if check.detail}
                      <code class="detail-code">{check.detail}</code>
                    {/if}
                    {#if check.fix}
                      <div class="fix-box">
                        <div class="fix-text">
                          <strong>Recommended Fix:</strong>
                          <span>{check.fix}</span>
                        </div>
                        <button
                          type="button"
                          class="copy-fix-btn"
                          onclick={() => void copyFix(check.fix!)}
                        >
                          Copy Fix
                        </button>
                      </div>
                    {/if}
                  </div>
                </div>
              </div>
            {/if}
          </li>
        {/each}
      </ul>

      {#if report.seeding.length > 0}
        <div class="seeding-box">
          <div class="seeding-head">
            <span class="material-icons" aria-hidden="true">hub</span>
            <strong>Active BitTorrent Seeding Lifecycle ({report.seeding.length})</strong>
          </div>
          <div class="seeding-list">
            {#each report.seeding as item (item.acquisition_id)}
              <div class="seeding-row">
                <code class="seed-id">{item.acquisition_id}</code>
                <span>Ratio {item.ratio.toFixed(2)} / {item.ratio_goal.toFixed(2)}</span>
                <span>Up {formatDiskSize(item.uploaded_bytes)}</span>
                <span>{Math.round(item.elapsed_secs / 60)}m seeded</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {:else}
      <p class="doctor-loading">Running host and integration probes...</p>
    {/if}
  </div>
</section>

<style>
  .doctor-panel {
    grid-column: 1 / -1;
  }

  .doctor-head {
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.6rem;
  }

  .head-left,
  .head-right {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .head-left h2 {
    margin: 0;
    font-size: 0.75rem;
    font-weight: 900;
    letter-spacing: 0.1em;
    color: var(--cui-text-primary);
  }

  .doctor-body {
    position: relative;
    z-index: 1;
    padding: 1rem 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .u238-banner {
    --banner-col: var(--cui-secondary);
    display: flex;
    align-items: center;
    gap: 0.85rem;
    padding: 0.75rem 1rem;
    border-radius: var(--cui-radius-surface, 10px);
    background: color-mix(in srgb, var(--banner-col) 10%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--banner-col) 36%, var(--cui-glass-border));
  }

  .u238-banner.is-warn {
    --banner-col: var(--cui-warning);
  }

  .u238-banner.is-fail {
    --banner-col: var(--cui-danger);
  }

  .u238-pulse {
    position: relative;
    flex: none;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--banner-col);
  }

  .u238-pulse::after {
    content: '';
    position: absolute;
    inset: -5px;
    border-radius: 50%;
    border: 2px solid var(--banner-col);
    animation: u238-ring 1.9s ease-out infinite;
  }

  @keyframes u238-ring {
    from {
      transform: scale(0.5);
      opacity: 0.95;
    }
    to {
      transform: scale(1.55);
      opacity: 0;
    }
  }

  .u238-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .u238-copy b {
    font-size: 0.86rem;
    font-weight: 800;
    color: var(--cui-text-primary);
  }

  .u238-copy small {
    font-size: 0.72rem;
    color: var(--cui-text-secondary);
  }

  .u072-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .u072-row {
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    border-left: 3px solid var(--c);
    padding: 0.6rem 0.85rem;
  }

  .row-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  .row-led {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 8px var(--c);
    flex-shrink: 0;
  }

  .row-sec {
    font-family: var(--cui-font-mono);
    font-size: 0.62rem;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--cui-surface-hover);
  }

  .row-title {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
  }

  .row-msg {
    font-size: 0.76rem;
    color: var(--cui-text-secondary);
    flex: 1;
    min-width: 180px;
  }

  .row-toggle {
    padding: 3px 9px;
    border-radius: 6px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    text-transform: uppercase;
    cursor: pointer;
  }

  .u072-drawer {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows 0.3s var(--cui-ease-emphasized);
  }

  .u072-drawer.is-open {
    grid-template-rows: 1fr;
  }

  .u072-drawer > div {
    min-height: 0;
    overflow: hidden;
  }

  .drawer-inner {
    margin-top: 0.55rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .detail-code {
    display: block;
    padding: 0.4rem 0.6rem;
    border-radius: 6px;
    background: var(--cui-input-bg);
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    word-break: break-all;
  }

  .fix-box {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem 0.65rem;
    border-radius: 6px;
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-glass-border));
  }

  .fix-text {
    font-size: 0.74rem;
    color: var(--cui-text-primary);
    flex: 1;
    min-width: 200px;
  }

  .copy-fix-btn {
    padding: 4px 10px;
    border-radius: 6px;
    border: 1px solid var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 800;
    text-transform: uppercase;
    cursor: pointer;
  }

  .seeding-box {
    padding: 0.7rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .seeding-head {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.76rem;
    color: var(--cui-primary);
  }

  .seeding-head .material-icons {
    font-size: 1rem;
  }

  .seeding-list {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .seeding-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
  }

  .seed-id {
    color: var(--cui-text-primary);
  }

  .doctor-error,
  .doctor-loading {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
    margin: 0;
  }

  .doctor-error {
    color: var(--cui-danger);
  }

  @media (prefers-reduced-motion: reduce) {
    .u238-pulse::after {
      animation: none;
    }
    .u072-drawer {
      transition: none;
    }
  }
</style>
