<!-- Lucian UX/UI Prompt #454 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#454 -->
<!-- Lucian UX/UI Prompt #238 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#238 -->
<!-- Lucian UX/UI Prompt #072 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#072 -->
<!-- Lucian UX/UI Prompt #008 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#008 -->
<script lang="ts">
  import { Check, CircleAlert, Copy, Network, RefreshCw, ShieldPlus } from 'lucide-svelte';
  import ShellIcon from '$lib/components/layout/ShellIcon.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { get as getStoreValue } from 'svelte/store';
  import { resolve } from '$app/paths';
  import { Badge, Button } from '@media-set/core-ui';
  import DubbingPrepSteps, {
    type PrepStepItem,
  } from '$lib/components/dubbing/DubbingPrepSteps.svelte';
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

  interface Props {
    maxPreviewChecks?: number;
    showAllChecks?: boolean;
  }

  let { maxPreviewChecks = 2, showAllChecks = false }: Props = $props();

  const PROBE_STAGES = [
    {
      id: 'storage',
      label: 'Storage & Mount Topology',
      match: (s: string) =>
        s.includes('storage') ||
        s.includes('mount') ||
        s.includes('disk') ||
        s.includes('fs') ||
        s.includes('hardlink'),
    },
    {
      id: 'database',
      label: 'SQLite & Filesystem Safety',
      match: (s: string) =>
        s.includes('database') ||
        s.includes('sqlite') ||
        s.includes('db') ||
        s.includes('config') ||
        s.includes('security'),
    },
    {
      id: 'providers',
      label: 'Providers & Integrations',
      match: (s: string) =>
        s.includes('provider') ||
        s.includes('metadata') ||
        s.includes('indexer') ||
        s.includes('integration') ||
        s.includes('network') ||
        s.includes('fshare') ||
        s.includes('prowlarr') ||
        s.includes('dubbing'),
    },
    {
      id: 'runtime',
      label: 'Runtime & Background Seeding',
      match: () => true,
    },
  ] as const;

  let report = $state<SystemDoctorReportDto | null>(null);
  let loading = $state(true);
  let probingLive = $state(false);
  let lastProbeLive = $state(false);
  let lastDurationMs = $state<number | null>(null);
  let error = $state('');
  let expandedIds = $state<Record<string, boolean>>({});
  let copiedCheckId = $state<string | null>(null);
  let copyResetTimer: ReturnType<typeof setTimeout> | null = null;

  let probeSteps = $state<PrepStepItem[]>([]);
  let probeDone = $state(false);
  let probeFailed = $state(false);
  let probeElapsedSeconds = $state(0);
  let showProbeSteps = $state(false);

  let probeTickTimer: ReturnType<typeof setTimeout> | null = null;
  let probeAdvanceTimer: ReturnType<typeof setTimeout> | null = null;
  let probeRevealTimer: ReturnType<typeof setTimeout> | null = null;

  function clearProbeTimers() {
    if (probeTickTimer) {
      clearTimeout(probeTickTimer);
      probeTickTimer = null;
    }
    if (probeAdvanceTimer) {
      clearTimeout(probeAdvanceTimer);
      probeAdvanceTimer = null;
    }
    if (probeRevealTimer) {
      clearTimeout(probeRevealTimer);
      probeRevealTimer = null;
    }
  }

  function reducedMotion(): boolean {
    return (
      typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    );
  }

  function scheduleTick() {
    probeTickTimer = setTimeout(() => {
      if (!loading) return;
      probeElapsedSeconds += 1;
      scheduleTick();
    }, 1000);
  }

  function scheduleAdvance(activeIdx: number) {
    probeAdvanceTimer = setTimeout(() => {
      if (!loading || probeDone || probeFailed) return;
      const nextIdx = Math.min(activeIdx + 1, PROBE_STAGES.length - 1);
      probeSteps = probeSteps.map((step, i) => {
        if (i < nextIdx) return { ...step, state: 'done', result: 'Checked', tone: 'mint' };
        if (i === nextIdx) return { ...step, state: 'run', detail: 'Probing…' };
        return step;
      });
      if (nextIdx < PROBE_STAGES.length - 1) {
        scheduleAdvance(nextIdx);
      }
    }, 260);
  }

  function normalizeDoctorReport(raw: SystemDoctorReportDto): SystemDoctorReportDto {
    const checks = Array.isArray(raw?.checks) ? raw.checks : [];
    const seeding = Array.isArray(raw?.seeding) ? raw.seeding : [];
    const okCount = checks.filter((c) => c.status === 'OK').length;
    const warnCount = checks.filter((c) => c.status === 'WARN').length;
    const failCount = checks.filter((c) => c.status === 'FAIL').length;
    return {
      ...raw,
      overall_status:
        raw?.overall_status ?? (failCount > 0 ? 'FAIL' : warnCount > 0 ? 'WARN' : 'OK'),
      checked_at_ms: typeof raw?.checked_at_ms === 'number' ? raw.checked_at_ms : Date.now(),
      checks,
      seeding,
      summary: raw?.summary ?? {
        ok: okCount,
        warn: warnCount,
        fail: failCount,
      },
    };
  }

  function buildCompletedSteps(rep: SystemDoctorReportDto): PrepStepItem[] {
    const remaining = Array.isArray(rep?.checks) ? [...rep.checks] : [];
    const seedingList = Array.isArray(rep?.seeding) ? rep.seeding : [];
    return PROBE_STAGES.map((stage, idx) => {
      const matched: DoctorCheckDto[] = [];
      for (let i = remaining.length - 1; i >= 0; i -= 1) {
        const check = remaining[i]!;
        const key = `${check.section} ${check.id} ${check.title}`.toLowerCase();
        if (idx === PROBE_STAGES.length - 1 || stage.match(key)) {
          matched.push(check);
          remaining.splice(i, 1);
        }
      }
      const fails = matched.filter((c) => c.status === 'FAIL').length;
      const warns = matched.filter((c) => c.status === 'WARN').length;
      const ok = matched.filter((c) => c.status === 'OK').length;

      if (fails > 0) {
        return {
          id: stage.id,
          label: stage.label,
          state: 'error',
          result: `${fails} FAIL${warns > 0 ? ` · ${warns} WARN` : ''}`,
          tone: 'danger',
        };
      }
      if (warns > 0) {
        return {
          id: stage.id,
          label: stage.label,
          state: 'warn',
          result: `${warns} WARN${ok > 0 ? ` · ${ok} OK` : ''}`,
          tone: 'warn',
        };
      }
      if (idx === PROBE_STAGES.length - 1 && seedingList.length > 0) {
        return {
          id: stage.id,
          label: stage.label,
          state: 'done',
          result: `${ok} OK · ${seedingList.length} seed`,
          tone: 'mint',
        };
      }
      return {
        id: stage.id,
        label: stage.label,
        state: 'done',
        result: matched.length > 0 ? `${ok} OK` : 'Ready',
        tone: 'mint',
      };
    });
  }

  const orderedChecks = $derived.by((): DoctorCheckDto[] => {
    if (!report) return [];
    const issues = report.checks.filter((c) => c.status !== 'OK');
    const healthy = report.checks.filter((c) => c.status === 'OK');
    const ordered = [...issues, ...healthy];
    if (showAllChecks || maxPreviewChecks > 2) return ordered;
    return ordered;
  });

  const probeMetaText = $derived.by((): string => {
    if (!report) return '';
    const time =
      report.checked_at_ms > 0
        ? new Date(report.checked_at_ms).toLocaleTimeString([], {
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
          })
        : '';
    const mode = lastProbeLive
      ? lastDurationMs != null
        ? `Live (${lastDurationMs}ms)`
        : 'Live'
      : 'Cached';
    return time ? `Last checked ${time} · ${mode}` : mode;
  });

  async function runChecks(live = false) {
    clearProbeTimers();
    loading = true;
    probingLive = live;
    error = '';
    probeDone = false;
    probeFailed = false;
    probeElapsedSeconds = 0;
    showProbeSteps = live || !report;
    probeSteps = PROBE_STAGES.map((stage, i) => ({
      id: stage.id,
      label: stage.label,
      state: i === 0 ? 'run' : 'wait',
      detail: i === 0 ? 'Probing…' : undefined,
    }));

    if (!live) {
      report = null;
    }

    scheduleTick();
    if (!reducedMotion()) {
      scheduleAdvance(0);
    }

    const startedAt = typeof performance !== 'undefined' ? performance.now() : Date.now();
    try {
      const nextRaw = await fetchSystemDoctor({ live });
      const next = normalizeDoctorReport(nextRaw);
      const elapsedMs = Math.max(
        1,
        Math.round(
          (typeof performance !== 'undefined' ? performance.now() : Date.now()) - startedAt,
        ),
      );
      clearProbeTimers();
      report = next;
      lastProbeLive = live;
      lastDurationMs = elapsedMs;
      probeElapsedSeconds = Math.max(1, Math.round(elapsedMs / 1000));
      probeSteps = buildCompletedSteps(next);
      probeDone = true;

      const autoExpand: Record<string, boolean> = {};
      for (const item of next.checks) {
        if (item.status !== 'OK') autoExpand[item.id] = true;
      }
      expandedIds = { ...autoExpand, ...expandedIds };

      const revealDelay = reducedMotion() ? 0 : live ? 850 : 280;
      probeRevealTimer = setTimeout(() => {
        showProbeSteps = false;
        probeRevealTimer = null;
      }, revealDelay);

      if (live) {
        const parts = [`${next.summary.ok} OK`];
        if (next.summary.warn > 0) {
          parts.push(`${next.summary.warn} ${next.summary.warn === 1 ? 'advisory' : 'advisories'}`);
        }
        if (next.summary.fail > 0) {
          parts.push(`${next.summary.fail} action needed`);
        }
        const summaryMsg = `Live probes finished in ${elapsedMs}ms — ${parts.join(', ')}.`;
        if (next.overall_status === 'FAIL') toasts.error(summaryMsg);
        else if (next.overall_status === 'WARN') toasts.warning(summaryMsg);
        else toasts.success(summaryMsg);
      }
    } catch (err) {
      clearProbeTimers();
      const message =
        err instanceof Error
          ? err.message
          : 'Could not run System Doctor probes. Check server connectivity and retry.';
      error = message;
      probeFailed = true;
      probeSteps = probeSteps.map((step, i) =>
        step.state === 'run' || i === 0
          ? { ...step, state: 'error', result: 'Failed', tone: 'danger' }
          : step,
      );
      showProbeSteps = true;
      report = null;
      expandedIds = {};
    } finally {
      loading = false;
      probingLive = false;
    }
  }

  function toggleRow(id: string) {
    expandedIds = { ...expandedIds, [id]: !expandedIds[id] };
  }

  async function copyFix(text: string, checkId: string) {
    const ok = await copyToClipboard(text);
    if (ok) {
      copiedCheckId = checkId;
      if (copyResetTimer) clearTimeout(copyResetTimer);
      copyResetTimer = setTimeout(() => {
        copiedCheckId = null;
        copyResetTimer = null;
      }, 1800);
      toasts.success('Fix instructions copied to clipboard.');
    } else toasts.error('Clipboard unavailable. Select and copy the fix text manually.');
  }

  function statusHeadline(rep: SystemDoctorReportDto): string {
    if (rep.overall_status === 'FAIL') return 'Action needed — failing preflight checks detected';
    if (rep.overall_status === 'WARN') return 'Review configuration advisories';
    return 'All reported checks passed';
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
      currentHeader.onSelect(action.tab as SettingsTabId);
    }
  }

  onMount(() => {
    void runChecks(false);
  });

  onDestroy(() => {
    clearProbeTimers();
    if (copyResetTimer) clearTimeout(copyResetTimer);
  });
</script>

<article class="doctor-panel bento-card ux" aria-labelledby="system-doctor-heading">
  <div class="doctor-head bento-head cyan-accent">
    <ShieldPlus size={18} aria-hidden="true" />
    <h3 id="system-doctor-heading">System Doctor</h3>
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
    {#if showProbeSteps || (loading && !report)}
      <div class="probe-stepper-wrap">
        <DubbingPrepSteps
          steps={probeSteps}
          done={probeDone}
          failed={probeFailed}
          workingLabel={probingLive ? 'Running live diagnostics' : 'Running preflight checks'}
          doneLabel={report ? `${report.checks.length} checks completed` : 'Diagnostics complete'}
          failedLabel="Diagnostics interrupted"
          elapsedSeconds={probeElapsedSeconds}
          canRetry={!loading}
          retryLabel="Re-run probes"
          onRetry={() => void runChecks(true)}
          ariaLabel="System Doctor diagnostic steps"
          compact
        />
        {#if error}
          <div class="doctor-error" role="alert">
            <CircleAlert size={16} aria-hidden="true" />
            <span>{error}</span>
          </div>
        {/if}
      </div>
    {:else if error}
      <div class="doctor-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{error}</span>
      </div>
    {:else if report}
      <div
        class="u238-banner"
        role="status"
        class:is-warn={report.overall_status === 'WARN'}
        class:is-fail={report.overall_status === 'FAIL'}
      >
        <span class="u238-pulse" aria-hidden="true"></span>
        <b class="banner-headline">{statusHeadline(report)}</b>
        <span class="banner-count mono">{report.checks.length} checks</span>
      </div>

      <div class="doctor-scroll-area">
        {#if orderedChecks.length === 0}
          <div class="doctor-empty-hint">
            <p>
              No detailed check results cached yet. Click <strong>Run probes</strong> to verify
              storage mounts, SQLite safety, metadata providers, and background seeding.
            </p>
          </div>
        {:else}
          <ul class="u072-list">
          {#each orderedChecks as check (check.id)}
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
                      <ShellIcon name={insight.action.icon} size={15} />
                      <span>{insight.action.label}</span>
                    </a>
                  {/if}
                  <button
                    type="button"
                    class="row-toggle"
                    aria-expanded={open}
                    onclick={() => toggleRow(check.id)}
                  >
                    {open ? 'Hide' : check.status === 'OK' ? 'Impact' : 'How to fix'}
                  </button>
                </div>
              </div>

              {#if open}
                <div class="drawer-inner">
                  <div class="impact-grid">
                    <div class="impact-cell">
                      <span class="impact-label">What was checked</span>
                      <p>{insight.whatChecked}</p>
                    </div>
                    <div class="impact-cell">
                      <span class="impact-label">Why it matters</span>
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
                        class:is-copied={copiedCheckId === check.id}
                        onclick={() => void copyFix(check.fix!, check.id)}
                      >
                        {#if copiedCheckId === check.id}
                          <Check size={13} aria-hidden="true" /> Copied
                        {:else}
                          <Copy size={13} aria-hidden="true" /> Copy fix
                        {/if}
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
        {/if}

        {#if report.seeding.length > 0}
          <div class="seeding-box">
            <div class="seeding-head">
              <Network size={15} aria-hidden="true" />
              <strong>Active background seeding ({report.seeding.length})</strong>
            </div>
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
  </div>

  <div class="doctor-footer">
    {#if probeMetaText && !loading}
      <span class="probe-meta">{probeMetaText}</span>
    {/if}
    {#if probeSteps.length > 0 && !loading && report}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => {
          showProbeSteps = !showProbeSteps;
        }}
      >
        {showProbeSteps ? 'View checks' : 'Probe steps'}
      </Button>
    {/if}
    <Button
      variant="primary"
      accent="var(--cui-primary)"
      size="sm"
      {loading}
      disabled={loading}
      onclick={() => void runChecks(true)}
      ><RefreshCw size={16} aria-hidden="true" />
      Run probes
    </Button>
  </div>
</article>

<style>
  .doctor-panel {
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    border-radius: var(--cui-radius-card, 8px);
    clip-path: none;
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .doctor-head {
    flex: none;
    flex-wrap: wrap;
    border-radius: 0;
    clip-path: none;
    padding: 14px 18px;
    background: color-mix(in srgb, var(--cui-surface-1) 80%, transparent);
    border-bottom: 1px solid var(--cui-line);
  }

  .doctor-head::before,
  .doctor-head::after {
    display: none;
  }

  .doctor-head h3 {
    margin-inline-end: auto;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    text-transform: none;
    letter-spacing: -0.01em;
    color: var(--cui-text-primary);
  }

  .head-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-wrap: wrap;
    min-width: 0;
  }

  .doctor-body {
    flex: 1 1 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 18px;
    min-width: 0;
  }

  .probe-stepper-wrap {
    flex: 1 1 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: flex-start;
    gap: var(--cui-space-sm);
    overflow-y: auto;
  }

  .u238-banner {
    --banner-col: var(--cui-success);
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    padding: 10px 14px;
    border-radius: var(--cui-radius-tag, 6px);
    background: color-mix(in srgb, var(--banner-col) 9%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--banner-col) 28%, var(--cui-line));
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
    flex: 1;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    min-width: 0;
  }

  .banner-count {
    flex: none;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  .doctor-scroll-area {
    flex: 1 1 0;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-inline-end: 6px;
    scrollbar-gutter: stable;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .doctor-empty-hint {
    padding: 28px 20px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px dashed var(--cui-line-strong);
    background: color-mix(in srgb, var(--cui-surface-1) 60%, transparent);
    text-align: center;
  }

  .doctor-empty-hint p {
    margin: 0 auto;
    max-width: 46ch;
    font-size: var(--cui-text-xs);
    line-height: 1.55;
    color: var(--cui-text-secondary);
  }

  .doctor-empty-hint strong {
    color: var(--cui-text-primary);
  }

  .u072-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .u072-row {
    min-width: 0;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-card, 8px);
    background: color-mix(in srgb, var(--cui-surface-1) 88%, transparent);
    padding: 11px 14px;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .u072-row:hover {
    border-color: var(--cui-line-strong);
  }

  .u072-row.is-warn,
  .u072-row.is-fail {
    border-color: color-mix(in srgb, var(--c) 45%, var(--cui-line));
  }

  .row-top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs) var(--cui-space-sm);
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
    font: 700 var(--cui-text-xs)/1 var(--cui-font-body);
    color: var(--c);
    padding: 3px 6px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--c) 38%, var(--cui-line));
    background: color-mix(in srgb, var(--c) 12%, var(--cui-surface-0));
  }

  .row-sec {
    flex-shrink: 0;
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    color: var(--cui-text-tertiary);
    padding: 3px 6px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-hover);
  }

  .row-title {
    max-width: 100%;
    overflow-wrap: anywhere;
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    flex-shrink: 0;
  }

  .row-msg {
    overflow-wrap: anywhere;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
    flex: 1 1 200px;
    min-width: 0;
  }

  .row-actions {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .row-action-link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 0 10px;
    border-radius: var(--cui-radius-tag, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    text-decoration: none;
    transition: background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .row-action-link:hover {
    background: color-mix(in srgb, var(--cui-primary) 16%, var(--cui-surface-0));
  }

  .row-action-link:focus-visible,
  .row-toggle:focus-visible,
  .copy-fix-btn:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .row-toggle {
    min-height: 30px;
    padding: 0 10px;
    border-radius: var(--cui-radius-tag, 6px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    cursor: pointer;
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-out),
      color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .row-toggle:hover {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .drawer-inner {
    margin-top: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .impact-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-xs);
  }

  .impact-cell {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
  }

  .impact-label {
    display: block;
    font: 600 var(--cui-text-xs)/1.2 var(--cui-font-body);
    color: var(--cui-text-tertiary);
  }

  .impact-cell p {
    margin: var(--cui-space-xxs) 0 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .fix-box {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, var(--cui-line));
    font-size: var(--cui-text-xs);
  }

  .copy-fix-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    padding: 0 10px;
    border-radius: var(--cui-radius-tag, 6px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-2));
    color: var(--cui-primary);
    font: 600 var(--cui-text-xs)/1 var(--cui-font-body);
    cursor: pointer;
    transition:
      background-color 0.2s var(--cui-ease-out),
      border-color 0.2s var(--cui-ease-out),
      color 0.2s var(--cui-ease-out);
  }

  .copy-fix-btn.is-copied {
    border-color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 16%, var(--cui-surface-2));
    color: var(--cui-secondary);
  }

  .copy-fix-btn:hover {
    background: color-mix(in srgb, var(--cui-primary) 20%, var(--cui-surface-2));
  }

  .detail-code {
    display: block;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border-radius: var(--cui-radius-tag, 6px);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-input-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .seeding-box {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-sm) var(--cui-space-md);
    border-radius: var(--cui-radius-tag, 6px);
    background: color-mix(in srgb, var(--cui-success) 5%, var(--cui-surface-2));
    border: 1px solid color-mix(in srgb, var(--cui-success) 24%, var(--cui-line));
    font-size: var(--cui-text-xs);
  }

  .seeding-head {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    color: var(--cui-success);
  }

  .seeding-list {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xxs);
  }

  .seeding-row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  .doctor-footer {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-md);
    border-top: 1px solid var(--cui-line);
  }

  .probe-meta {
    margin-inline-end: auto;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .doctor-error {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    font-size: var(--cui-text-sm);
    color: var(--cui-danger);
  }

  @media (max-width: 900px) {
    .doctor-panel {
      height: auto;
      overflow: visible;
    }

    .doctor-body {
      overflow: visible;
    }

    .doctor-scroll-area {
      overflow: visible;
      padding-inline-end: 0;
    }
  }

  @media (max-width: 640px) {
    .impact-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u072-row,
    .row-action-link,
    .row-toggle {
      transition: none;
    }
  }
</style>
