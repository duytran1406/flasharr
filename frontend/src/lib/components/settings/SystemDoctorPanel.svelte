<!-- Lucian UX/UI Prompt #238 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#238 -->
<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->
<script lang="ts">
  import { CircleAlert, ClipboardList, Network, RefreshCw, ShieldPlus, X } from 'lucide-svelte';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  /**
   * Compact System Doctor Summary Tile + Full Diagnostic Modal (`SystemDoctorPanel.svelte`).
   * Surfaces overall health status, check counters, and top advisory in a compact tile,
   * while opening the full interactive diagnostic report inside `@media-set/core-ui` `<Modal>`.
   */
  import { onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { fetchSystemDoctor } from '$lib/api/p0';
  import type { DoctorCheckDto } from '$lib/api/generated/DoctorCheckDto';
  import type { SystemDoctorReportDto } from '$lib/api/generated/SystemDoctorReportDto';
  import { formatDiskSize } from '$lib/stores/arr';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import type { SettingsTabId } from './settingsTabs';
  import {
    doctorImpactForCheck,
    doctorStatusLabel,
    type DoctorQuickAction,
  } from './settingsUxHelpers';

  let report = $state<SystemDoctorReportDto | null>(null);
  let loading = $state(true);
  let error = $state('');
  let modalOpen = $state(false);
  let expandedIds = $state<Record<string, boolean>>({});

  const previewChecks = $derived.by((): DoctorCheckDto[] => {
    if (!report) return [];
    const issues = report.checks.filter((c) => c.status !== 'OK');
    if (issues.length > 0) return issues.slice(0, 2);
    return report.checks.slice(0, 2);
  });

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
      error =
        err instanceof Error
          ? err.message
          : 'Could not run System Doctor probes. Check server connectivity and retry.';
    } finally {
      loading = false;
    }
  }

  function toggleRow(id: string) {
    expandedIds = { ...expandedIds, [id]: !expandedIds[id] };
  }

  async function copyFix(text: string) {
    const ok = await copyToClipboard(text);
    if (ok) toasts.success('Fix instructions copied to clipboard.');
    else toasts.error('Clipboard unavailable. Select and copy the fix text manually.');
  }

  function statusHeadline(rep: SystemDoctorReportDto): string {
    if (rep.overall_status === 'FAIL') return 'Action needed — failing preflight checks detected';
    if (rep.overall_status === 'WARN') return 'Online with configuration advisories';
    return 'All preflight checks passed — hardlinks, database & providers ready';
  }

  function statusColorVar(st: DoctorCheckDto['status']): string {
    if (st === 'FAIL') return 'var(--cui-danger)';
    if (st === 'WARN') return 'var(--cui-warning)';
    return 'var(--cui-secondary)';
  }

  function handleActionClick(event: MouseEvent, action: DoctorQuickAction) {
    if (!action.tab) return;
    if (
      event.defaultPrevented ||
      event.button !== 0 ||
      event.metaKey ||
      event.ctrlKey ||
      event.shiftKey ||
      event.altKey
    ) {
      return;
    }
    const currentHeader = getStoreValue(pageHeader);
    if (currentHeader?.kind === 'tabs' && currentHeader.tabs.some((tab) => tab.id === action.tab)) {
      event.preventDefault();
      modalOpen = false;
      currentHeader.onSelect(action.tab as SettingsTabId);
    }
  }

  onMount(() => {
    void runChecks();
  });
</script>

<article class="doctor-panel ux" aria-labelledby="system-doctor-heading">
  <div class="doctor-head bento-head cyan-accent">
    <div class="head-left">
      <span class="head-icon"><ShieldPlus size={18} aria-hidden="true" /></span>
      <h3 id="system-doctor-heading">ACTIONABLE SYSTEM DOCTOR</h3>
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
    </div>
  </div>

  <div class="doctor-body">
    {#if error}
      <div class="doctor-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{error}</span>
      </div>
    {:else if report}
      <div
        class="u238-banner"
        class:is-warn={report.overall_status === 'WARN'}
        class:is-fail={report.overall_status === 'FAIL'}
      >
        <span class="u238-pulse" aria-hidden="true"></span>
        <b class="banner-headline">{statusHeadline(report)}</b>
      </div>

      <ul class="compact-checks">
        {#each previewChecks as check (check.id)}
          <li class="u072-row compact" style={`--c:${statusColorVar(check.status)}`}>
            <span class="row-led" aria-hidden="true"></span>
            <span class="row-status-pill">{doctorStatusLabel(check.status)}</span>
            <strong class="row-title">{check.title}</strong>
            <span class="row-msg">{check.message}</span>
          </li>
        {/each}
      </ul>

      {#if report.seeding.length > 0}
        <div class="seed-pill-note">
          <Network size={16} aria-hidden="true" />
          <span>{report.seeding.length} background seeding transfers active</span>
        </div>
      {/if}
    {:else}
      <p class="doctor-loading">Running storage, hardlink, and provider probes…</p>
    {/if}
  </div>

  <div class="doctor-footer">
    <Button variant="ghost" size="sm" {loading} disabled={loading} onclick={() => void runChecks()}
      ><RefreshCw size={16} aria-hidden="true" />
      Run Probes
    </Button>
    <Button
      variant="secondary"
      size="sm"
      disabled={!report && !error}
      onclick={() => (modalOpen = true)}
      ><ClipboardList size={16} aria-hidden="true" />
      Inspect Report ({report?.checks.length ?? 0})
    </Button>
  </div>
</article>

<Modal
  open={modalOpen}
  onClose={() => (modalOpen = false)}
  maxWidth="840px"
  accent="var(--cui-primary)"
  ariaLabel="Actionable System Doctor Diagnostics"
>
  {#snippet header()}
    <div class="modal-head-wrap">
      <div>
        <div class="modal-title-line">
          <span class="modal-icon"><ShieldPlus size={18} aria-hidden="true" /></span>
          <h3>Actionable System Doctor</h3>
          {#if report}
            <Badge variant="success" size="xs">{report.summary.ok} OK</Badge>
            {#if report.summary.warn > 0}
              <Badge variant="warning" size="xs">{report.summary.warn} WARN</Badge>
            {/if}
            {#if report.summary.fail > 0}
              <Badge variant="danger" size="xs">{report.summary.fail} FAIL</Badge>
            {/if}
          {/if}
        </div>
        <p class="modal-sub">
          Preflight diagnostics for instant hardlinks, SQLite filesystem safety, disk headroom, and
          providers.
        </p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close System Doctor dialog"
        onclick={() => (modalOpen = false)}
      >
        <X size={18} aria-hidden="true" />
      </button>
    </div>
  {/snippet}

  {#if report}
    <div class="modal-stack">
      <ul class="u072-list">
        {#each report.checks as check (check.id)}
          {@const open = Boolean(expandedIds[check.id])}
          {@const insight = doctorImpactForCheck(check.id, check.status)}
          <li
            class="u072-row"
            class:is-warn={check.status === 'WARN'}
            class:is-fail={check.status === 'FAIL'}
            style={`--c:${statusColorVar(check.status)}`}
          >
            <div class="row-top">
              <span class="row-led" aria-hidden="true"></span>
              <span class="row-status-pill">{doctorStatusLabel(check.status)}</span>
              <span class="row-sec">{check.section}</span>
              <strong class="row-title">{check.title}</strong>
              <span class="row-msg">{check.message}</span>

              <div class="row-actions">
                {#if insight.action}
                  <a
                    class="row-action-link"
                    href={resolve(
                      (insight.action.tab
                        ? `/settings?tab=${insight.action.tab}`
                        : insight.action.href) as '/settings',
                    )}
                    onclick={(event) => handleActionClick(event, insight.action!)}
                  >
                    <ShellIcon name={insight.action.icon} size={16} />
                    <span>{insight.action.label}</span>
                  </a>
                {/if}
                <button
                  type="button"
                  class="row-toggle"
                  aria-expanded={open}
                  onclick={() => toggleRow(check.id)}
                >
                  {open ? 'Hide' : check.status === 'OK' ? 'Impact' : 'How to Fix'}
                </button>
              </div>
            </div>

            {#if open}
              <div class="drawer-inner">
                <div class="impact-grid">
                  <div class="impact-cell">
                    <span class="impact-label">WHAT WAS CHECKED</span>
                    <p>{insight.whatChecked}</p>
                  </div>
                  <div class="impact-cell">
                    <span class="impact-label">WHY IT MATTERS</span>
                    <p>{insight.whyItMatters}</p>
                  </div>
                </div>

                {#if check.fix}
                  <div class="fix-box">
                    <div class="fix-text">
                      <strong>How to fix:</strong>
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

                {#if check.detail}
                  <code class="detail-code">{check.detail}</code>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>

      {#if report.seeding.length > 0}
        <div class="seeding-box">
          <strong>Active Background Seeding ({report.seeding.length})</strong>
          <div class="seeding-list">
            {#each report.seeding as item (item.acquisition_id)}
              <div class="seeding-row">
                <code>{item.acquisition_id}</code>
                <span>Ratio {item.ratio.toFixed(2)} / {item.ratio_goal.toFixed(2)}×</span>
                <span>Uploaded {formatDiskSize(item.uploaded_bytes)}</span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    <div class="modal-footer-bar">
      <Button
        variant="ghost"
        size="sm"
        {loading}
        disabled={loading}
        onclick={() => void runChecks()}
        ><RefreshCw size={16} aria-hidden="true" />
        Re-run Probes
      </Button>
      <Button variant="primary" size="sm" onclick={() => (modalOpen = false)}>Close</Button>
    </div>
  {/snippet}
</Modal>

<style>
  .doctor-panel {
    border-radius: var(--cui-radius-card);
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-width: 0;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-glass);
    box-shadow: var(--cui-shadow-glass);
    overflow: hidden;
  }

  .doctor-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .head-left,
  .head-right {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    flex-wrap: wrap;
    min-width: 0;
  }

  .head-icon {
    color: var(--cui-primary);
    font-size: 1.15rem;
  }

  .head-left h3 {
    margin: 0;
    font: 600 var(--cui-text-sm)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }

  .doctor-body {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.85rem 1rem;
    min-width: 0;
  }

  .u238-banner {
    --banner-col: var(--cui-secondary);
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 0.55rem 0.75rem;
    border-radius: var(--cui-radius-control, 8px);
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
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--banner-col);
  }

  .banner-headline {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
    min-width: 0;
  }

  .compact-checks,
  .u072-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .u072-row {
    min-width: 0;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--c) 5%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--c) 24%, var(--cui-glass-border));
    padding: 0.55rem 0.75rem;
  }

  .u072-row.compact {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.4rem 0;
    background: transparent;
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .u072-row.compact .row-msg {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .u072-row.is-warn,
  .u072-row.is-fail {
    background: color-mix(in srgb, var(--c) 9%, var(--cui-surface-2));
    border-color: color-mix(in srgb, var(--c) 40%, var(--cui-glass-border));
  }

  .row-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem 0.6rem;
    min-width: 0;
  }

  .row-led {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c);
    flex-shrink: 0;
  }

  .row-status-pill {
    flex-shrink: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--c);
    padding: 2px 5px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--c) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--c) 12%, var(--cui-surface-0));
  }

  .row-sec {
    flex-shrink: 0;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
    padding: 2px 5px;
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-surface-hover);
  }

  .row-title {
    max-width: 100%;
    overflow-wrap: anywhere;
    font-size: 0.78rem;
    color: var(--cui-text-primary);
    flex-shrink: 0;
  }

  .row-msg {
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-secondary);
    flex: 1;
    min-width: 0;
  }

  .seed-pill-note {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-secondary);
  }

  .doctor-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    padding: 0.65rem 1rem;
    border-top: 1px solid var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 65%, transparent);
  }

  .doctor-error,
  .doctor-loading {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .doctor-error {
    color: var(--cui-danger);
  }

  /* ── Modal ── */
  .modal-head-wrap {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--cui-space-md);
    width: 100%;
  }

  .modal-title-line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.25rem;
  }

  .modal-title-line h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 4px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .modal-stack {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .row-actions {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .row-action-link {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    min-height: 28px;
    padding: 0 0.55rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 700 var(--cui-text-xs)/1 var(--cui-font-mono);
    text-decoration: none;
  }

  .row-toggle {
    min-height: 28px;
    padding: 0 0.6rem;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-0);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    cursor: pointer;
  }

  .drawer-inner {
    margin-top: 0.5rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .impact-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
  }

  .impact-cell {
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-surface-0) 70%, transparent);
  }

  .impact-label {
    display: block;
    font: 800 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
  }

  .impact-cell p {
    margin: 3px 0 0;
    font-size: var(--cui-text-sm);
    line-height: 1.4;
    color: var(--cui-text-secondary);
  }

  .fix-box {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding: 0.5rem 0.65rem;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    font-size: var(--cui-text-xs);
  }

  .copy-fix-btn {
    min-height: 28px;
    padding: 3px 9px;
    border-radius: var(--cui-radius-sm, 6px);
    border: 1px solid var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 15%, var(--cui-surface-2));
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 800;
    cursor: pointer;
  }

  .detail-code {
    display: block;
    padding: 0.4rem 0;
    background: transparent;
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm, 6px);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .seeding-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0.65rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    background: color-mix(in srgb, var(--cui-secondary) 5%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 24%, var(--cui-glass-border));
    font-size: var(--cui-text-xs);
  }

  .seeding-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .seeding-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .modal-footer-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }

  @media (max-width: 640px) {
    .impact-grid {
      grid-template-columns: 1fr;
    }
  }
  @media (max-width: 600px) {
    .u072-row.compact {
      flex-wrap: wrap;
    }
    .u072-row.compact .row-msg {
      flex-basis: 100%;
      white-space: normal;
    }
  }
</style>
