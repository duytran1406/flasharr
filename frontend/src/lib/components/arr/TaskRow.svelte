<script lang="ts">
  import { Clock, Hourglass, Info, Play, Radar, RefreshCw, Rss, Search } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Scheduled Task Row (`TaskRow.svelte`).
   * Keeps table rows crisp (title + scope badge + cadence + relative times + Run Now)
   * while exposing full plain-English job summary & timestamps inside `<Modal>`.
   */
  import { Badge, Button } from '@media-set/core-ui';
  import { formatExactTimestamp, formatRelativeFuture, formatRelativeTime } from './arrOpsHelpers';

  export interface TaskRowModel {
    displayKey: string;
    wireName: string;
    title: string;
    scope: string;
    summary: string;
    interval: string;
    lastExecution: number | null;
    nextExecution: number | null;
  }

  interface Props {
    job: TaskRowModel;
    running?: boolean;
    onRun: (wireName: string) => void;
    onInspect?: (job: TaskRowModel) => void;
  }

  let { job, running = false, onRun, onInspect }: Props = $props();

  const JOB_ICONS: Record<string, typeof Clock> = {
    release_gates: Hourglass,
    rss_sync: Rss,
    wanted_search: Search,
    metadata_refresh: RefreshCw,
    library_rescan: Radar,
  };

  function humanizeScope(raw: string): string {
    return raw
      .replace(/Fshare FTS5/gi, 'Catalogs')
      .replace(/Root Folders \+ MediaProbe/gi, 'Library Folders + File Check')
      .replace(/MediaProbe/gi, 'File Check');
  }

  function humanizeSummary(raw: string): string {
    return raw
      .replace(/Fshare FTS5 catalog deltas/gi, 'Fshare catalog updates')
      .replace(/in the embedded SQLite catalog/gi, 'in your library catalog')
      .replace(/root folders/gi, 'library folders');
  }

  const JobIcon = $derived(JOB_ICONS[job.displayKey] ?? Clock);
  const scopeLabel = $derived(humanizeScope(job.scope));
  const summaryText = $derived(humanizeSummary(job.summary));
  const cadenceLabel = $derived(
    job.interval.toLowerCase().startsWith('every') || job.interval.toLowerCase() === 'on demand'
      ? job.interval
      : `Every ${job.interval}`,
  );
  const exactLast = $derived(formatExactTimestamp(job.lastExecution));
  const exactNext = $derived(formatExactTimestamp(job.nextExecution));
</script>

<tr>
  <td class="cell-job">
    <div class="job-lead">
      <div class="job-icon-box" aria-hidden="true">
        <JobIcon size={18} aria-hidden="true" />
      </div>

      <div class="job-copy">
        <div class="job-header">
          <span class="job-title">{job.title}</span>
          <Badge variant="grey" size="xs">{scopeLabel}</Badge>
        </div>
        <p class="job-summary" title={summaryText}>{summaryText}</p>
      </div>
    </div>
  </td>

  <td>
    <span class="cadence-badge">{cadenceLabel}</span>
  </td>

  <td class="cell-time" title={exactLast}>
    <span class="ts-sub" class:executed={job.lastExecution !== null}>
      {formatRelativeTime(job.lastExecution)}
    </span>
    <span class="ts-main">{job.lastExecution !== null ? exactLast : '-'}</span>
  </td>

  <td class="cell-time" title={exactNext}>
    <span class="ts-sub next">{formatRelativeFuture(job.nextExecution)}</span>
    <span class="ts-main">{job.nextExecution !== null ? exactNext : '-'}</span>
  </td>

  <td class="cell-actions">
    <div class="actions">
      {#if onInspect}
        <button
          type="button"
          class="icon-btn"
          aria-label={`Inspect ${job.title}`}
          title="Inspect task details"
          onclick={() => onInspect(job)}
        >
          <Info size={16} aria-hidden="true" />
        </button>
      {/if}
      <Button variant="primary" size="sm" loading={running} onclick={() => onRun(job.wireName)}
        ><Play size={16} aria-hidden="true" />
        {running ? 'Running…' : 'Run Now'}
      </Button>
    </div>
  </td>
</tr>

<style>
  td {
    padding: 0.65rem var(--cui-space-md);
    text-align: left;
    border-bottom: 1px solid var(--cui-glass-border);
    vertical-align: middle;
  }

  tr {
    transition: background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  tr:hover {
    background: var(--cui-surface-hover);
  }

  .cell-job {
    max-width: 30rem;
  }

  .job-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    min-width: 0;
  }

  .job-icon-box {
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-sm);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2));
    color: var(--cui-primary);
  }

  .job-copy {
    min-width: 0;
    flex: 1;
  }

  .job-header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .job-title {
    font-family: var(--cui-font-heading);
    font-size: 0.92rem;
    font-weight: 600;
    color: var(--cui-text-primary);
  }

  .job-summary {
    margin: 2px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cadence-badge {
    display: inline-flex;
    align-items: center;
    padding: 3px 9px;
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg-heavy);
    border: 1px solid var(--cui-glass-border);
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
    white-space: nowrap;
  }

  .cell-time {
    white-space: nowrap;
  }

  .ts-sub {
    display: block;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .ts-sub.executed {
    color: var(--cui-secondary);
  }

  .ts-sub.next {
    color: var(--cui-primary);
  }

  .ts-main {
    display: block;
    margin-top: 2px;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-tertiary);
  }

  .cell-actions {
    text-align: end;
    white-space: nowrap;
  }

  .actions {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    padding: 0;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .icon-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-glass-border-active);
  }

  @media (pointer: coarse) {
    .icon-btn {
      min-width: var(--cui-touch-min);
      min-height: var(--cui-touch-min);
    }
  }
</style>
